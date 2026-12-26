use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use windows::Win32::Foundation::{HANDLE, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    COLORONCOLOR, GdiFlush, GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint, MonitorFromWindow, SRCCOPY,
    SetStretchBltMode, StretchBlt,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_WICPixelFormat24bppBGR, GUID_WICPixelFormat32bppBGR, IWICBitmapSource,
    IWICImagingFactory, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant, WICConvertBitmapSource,
};
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel,
};
use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, STATFLAG_NONAME, STATSTG, STREAM_SEEK_SET,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Ole::{SafeArrayDestroy, SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, GetCurrentThread, GetCurrentThreadId, OpenProcessToken, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BSTR, HSTRING, Interface, PWSTR};

use crate::desk::{Action, Area, Button, Desk, Element, Interrupt, Picture, Target, View};
use crate::guard;
use crate::remote::frame::Piece;
use crate::remote::hands::Finger;
use crate::system::{
    Canvas, DpiScope, FRAME_HOST, OwnedHandle, ScreenDc, child_windows, cloaked, open_process, process_image, top_level_windows,
    window_process,
};

const LOOK_LIMIT: Duration = Duration::from_millis(1500);
const BULK_LIMIT_MS: u32 = 900;
const PATTERN_LIMIT_MS: u32 = 1000;
const LOOK_REPLY: Duration = Duration::from_secs(6);
const ACT_LIMIT: Duration = Duration::from_secs(45);
const MAX_ELEMENTS: usize = 150;
const MAX_INTERACTIVE: usize = 120;
const MAX_SCANNED: i32 = 4000;
const MAX_NAME: usize = 120;
const MAX_VALUE: usize = 300;
const MAX_ROOTS: usize = 6;
const MAX_WINDOWS: usize = 25;
const PICTURE_SIDE: u32 = 1280;
const PICTURE_QUALITY: f32 = 0.7;
const HIGH_INTEGRITY: u32 = 0x3000;
const CHANGED_TILES: usize = 24;
const TYPED_AT_ONCE: usize = 120;
const GLANCE: (i32, i32) = (160, 100);

const START_GRACE_MS: u64 = 800;
const MOUSE_REST_MS: u64 = 700;
const MOUSE_JITTER: i32 = 8;
const MOUSE_TRAVEL: i32 = 60;
const INTERRUPT_SHOWN_MS: u64 = 1000;
const WATCH_TICK_MS: u32 = 100;
const PANEL_TYPING_MS: u64 = 6000;
const MOUSE_WAIT: Duration = Duration::from_secs(3);
const PANEL_WAIT: Duration = Duration::from_secs(20);

const PROTECTED: &[&str] = &["consent.exe", "CredentialUIBroker.exe", "LogonUI.exe", "LockApp.exe", "CredentialEnrollmentManager.exe"];
const PROTECTED_CLASSES: &[&str] = &["Credential Dialog Xaml Host"];
const DESKTOP_CLASSES: &[&str] = &["Progman", "WorkerW", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"];
const IGNORED_CLASSES: &[&str] = &["tooltips_class32", "SysShadow", "ForegroundStaging", "IME", "MSCTFIME UI"];

struct Watch {
    started: Instant,
    escape: AtomicBool,
    interrupted_at: AtomicU64,
    moved_at: AtomicU64,
    panel_typed_at: AtomicU64,
}

impl Watch {
    fn new() -> Self {
        Self {
            started: Instant::now(),
            escape: AtomicBool::new(false),
            interrupted_at: AtomicU64::new(0),
            moved_at: AtomicU64::new(0),
            panel_typed_at: AtomicU64::new(0),
        }
    }

    fn now(&self) -> u64 {
        self.started.elapsed().as_millis() as u64 + 1
    }

    fn within(&self, stamp: &AtomicU64, window_ms: u64) -> bool {
        let at = stamp.load(Ordering::Relaxed);
        at != 0 && self.now().saturating_sub(at) < window_ms
    }

    fn interrupt(&self) -> Option<Interrupt> {
        if self.escape.load(Ordering::Relaxed) {
            return Some(Interrupt::Escape);
        }
        self.within(&self.interrupted_at, INTERRUPT_SHOWN_MS).then_some(Interrupt::Mouse)
    }

    fn mouse_moving(&self) -> bool {
        self.within(&self.moved_at, MOUSE_REST_MS + 2 * u64::from(WATCH_TICK_MS))
    }

    fn typing_in_panel(&self) -> bool {
        self.within(&self.panel_typed_at, PANEL_TYPING_MS)
    }
}

struct HookState {
    watch: Arc<Watch>,
    anchor: Cell<Option<POINT>>,
    last_event: Cell<u64>,
    travelled: Cell<bool>,
}

thread_local! {
    static HOOK: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

impl HookState {
    fn new(watch: Arc<Watch>) -> Self {
        Self { watch, anchor: Cell::new(None), last_event: Cell::new(0), travelled: Cell::new(false) }
    }

    fn mouse(&self, message: u32, at: POINT, injected: bool, over_panel: impl Fn(POINT) -> bool) {
        let now = self.watch.now();
        if injected || now < START_GRACE_MS {
            self.anchor.set(Some(at));
            self.travelled.set(false);
            return;
        }
        if message != WM_MOUSEMOVE {
            let presses =
                matches!(message, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL | WM_MOUSEHWHEEL);
            if presses && !over_panel(at) {
                self.watch.interrupted_at.store(now, Ordering::Relaxed);
            }
            return;
        }
        let rested = now.saturating_sub(self.last_event.replace(now)) > MOUSE_REST_MS;
        let from = match self.anchor.get() {
            Some(from) if !rested => from,
            _ => {
                self.anchor.set(Some(at));
                return;
            }
        };
        let distance = (at.x - from.x).abs().max((at.y - from.y).abs());
        if distance > MOUSE_JITTER {
            self.watch.moved_at.store(now, Ordering::Relaxed);
        }
        if distance > MOUSE_TRAVEL {
            self.travelled.set(true);
        }
    }

    fn tick(&self, over_panel: impl Fn() -> bool) {
        let now = self.watch.now();
        if self.travelled.get() && now.saturating_sub(self.last_event.get()) >= MOUSE_REST_MS {
            self.travelled.set(false);
            if !over_panel() {
                self.watch.interrupted_at.store(now, Ordering::Relaxed);
            }
        }
    }

    fn key(&self, message: u32, key: VIRTUAL_KEY, injected: bool, in_panel: impl Fn() -> bool) {
        if injected || !matches!(message, WM_KEYDOWN | WM_SYSKEYDOWN) {
            return;
        }
        if key == VK_ESCAPE {
            self.watch.escape.store(true, Ordering::Relaxed);
            return;
        }
        let now = self.watch.now();
        if now < START_GRACE_MS || !types_something(key) {
            return;
        }
        let stamp = if in_panel() { &self.watch.panel_typed_at } else { &self.watch.interrupted_at };
        stamp.store(now, Ordering::Relaxed);
    }
}

fn types_something(key: VIRTUAL_KEY) -> bool {
    let modifiers = [
        VK_SHIFT,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_CONTROL,
        VK_LCONTROL,
        VK_RCONTROL,
        VK_MENU,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
        VK_CAPITAL,
        VK_NUMLOCK,
        VK_SCROLL,
    ];
    !modifiers.contains(&key) && !(VK_BROWSER_BACK.0..=VK_LAUNCH_APP2.0).contains(&key.0) && key.0 < 0xE0
}

fn is_own(window: HWND) -> bool {
    window_process(window) == unsafe { GetCurrentProcessId() }
}

fn own_window_at(point: POINT) -> bool {
    let click_through = WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0;
    window_at(point).is_some_and(|w| is_own(w) && unsafe { GetWindowLongW(w, GWL_EXSTYLE) } as u32 & click_through != click_through)
}

fn pointer() -> Option<POINT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok().map(|()| point)
}

fn pointer_on_panel() -> bool {
    pointer().is_some_and(own_window_at)
}

fn panel_in_front() -> bool {
    foreground().is_some_and(is_own)
}

unsafe extern "system" fn on_key(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = unsafe { &*(data.0 as *const KBDLLHOOKSTRUCT) };
        let injected = event.flags.contains(LLKHF_INJECTED);
        HOOK.with_borrow(|h| h.iter().for_each(|h| h.key(message.0 as u32, VIRTUAL_KEY(event.vkCode as u16), injected, panel_in_front)));
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

unsafe extern "system" fn on_mouse(code: i32, message: WPARAM, data: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let event = unsafe { &*(data.0 as *const MSLLHOOKSTRUCT) };
        let injected = event.flags & LLMHF_INJECTED != 0;
        HOOK.with_borrow(|h| h.iter().for_each(|h| h.mouse(message.0 as u32, event.pt, injected, own_window_at)));
    }
    unsafe { CallNextHookEx(None, code, message, data) }
}

struct Hooks {
    thread: u32,
    join: Option<JoinHandle<()>>,
}

impl Hooks {
    fn install(watch: Arc<Watch>) -> Result<Self> {
        let (ready, installed) = mpsc::sync_channel(1);
        let join = std::thread::Builder::new().name("input-watch".into()).stack_size(256 << 10).spawn(move || {
            let _dpi = DpiScope::physical_pixels();
            HOOK.with_borrow_mut(|h| *h = Some(HookState::new(watch)));
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
                let mut message = MSG::default();
                let _ = PeekMessageW(&mut message, None, 0, 0, PM_NOREMOVE);
                let module = GetModuleHandleW(None).ok().map(|m| HINSTANCE(m.0));
                let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), module, 0);
                let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), module, 0);
                let timer = SetTimer(None, 0, WATCH_TICK_MS, None);
                let works = keyboard.is_ok() && mouse.is_ok() && timer != 0;
                let _ = ready.send(works.then(|| GetCurrentThreadId()));
                while works && GetMessageW(&mut message, None, 0, 0).as_bool() {
                    if message.message == WM_TIMER {
                        HOOK.with_borrow(|h| h.iter().for_each(|h| h.tick(pointer_on_panel)));
                    }
                }
                let _ = KillTimer(None, timer);
                for hook in [keyboard, mouse].into_iter().flatten() {
                    let _ = UnhookWindowsHookEx(hook);
                }
            }
            HOOK.with_borrow_mut(|h| *h = None);
        })?;
        let thread = installed.recv().ok().flatten().context("Windows did not let me watch for the Escape key, so I will not start")?;
        Ok(Self { thread, join: Some(join) })
    }
}

impl Drop for Hooks {
    fn drop(&mut self) {
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

type Work = Box<dyn FnOnce(&mut Session) + Send>;

pub struct Desktop {
    work: mpsc::Sender<Work>,
    watch: Arc<Watch>,
    _hooks: Hooks,
}

impl Desktop {
    pub fn start() -> Result<Self> {
        let watch = Arc::new(Watch::new());
        let (work, queue) = mpsc::channel::<Work>();
        let (ready, opened) = mpsc::sync_channel(1);
        let shared = watch.clone();
        std::thread::Builder::new().name("screen".into()).spawn(move || {
            let _dpi = DpiScope::physical_pixels();
            let Ok(_com) = SharedCom::enter() else { return };
            match Session::open(shared) {
                Ok(mut session) => {
                    let _ = ready.send(Ok(()));
                    drop(ready);
                    while let Ok(job) = queue.recv() {
                        job(&mut session);
                    }
                }
                Err(error) => {
                    let _ = ready.send(Err(error));
                }
            }
        })?;
        opened.recv().context("Windows screen reading could not be started")??;
        let hooks = Hooks::install(watch.clone())?;
        Ok(Self { work, watch, _hooks: hooks })
    }

    fn ask<T: Send + 'static>(&self, limit: Duration, job: impl FnOnce(&mut Session) -> Result<T> + Send + 'static) -> Result<T> {
        let (reply, answer) = mpsc::sync_channel(1);
        let deadline = Instant::now() + limit;
        self.work
            .send(Box::new(move |session| {
                session.deadline = deadline;
                let result = if Instant::now() < deadline { job(session) } else { Err(anyhow!("it took too long")) };
                let _ = reply.send(result);
            }))
            .map_err(|_| anyhow!("screen control has stopped"))?;
        match answer.recv_timeout(limit + Duration::from_secs(1)) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => bail!("the app is not responding"),
            Err(mpsc::RecvTimeoutError::Disconnected) => bail!("screen control has stopped"),
        }
    }
}

impl Desk for Desktop {
    fn look(&self, picture: bool) -> Result<View> {
        self.ask(LOOK_REPLY, move |s| s.look(picture))
    }

    fn act(&self, action: &Action) -> Result<()> {
        let action = action.clone();
        self.ask(ACT_LIMIT, move |s| s.act(&action))
    }

    fn settle(&self, limit: Duration) {
        let _ = self.ask(limit + Duration::from_millis(200), move |s| {
            s.settle(limit);
            Ok(())
        });
    }

    fn locate(&self, target: Target) -> Result<Area> {
        self.ask(LOOK_REPLY, move |s| s.locate(target))
    }

    fn interrupted(&self) -> Option<Interrupt> {
        self.watch.interrupt()
    }
}

pub(crate) struct SharedCom;

impl SharedCom {
    pub(crate) fn enter() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.ok()?;
        Ok(Self)
    }
}

impl Drop for SharedCom {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

#[derive(Clone)]
struct Item {
    element: IUIAutomationElement,
    root: HWND,
    kind: UIA_CONTROLTYPE_ID,
    name: String,
    secret: bool,
}

struct Found {
    item: Item,
    shown: Element,
    interactive: bool,
}

struct Session {
    automation: IUIAutomation,
    timeouts: Option<IUIAutomation2>,
    cache: IUIAutomationCacheRequest,
    wanted: IUIAutomationCondition,
    controls: IUIAutomationCondition,
    watch: Arc<Watch>,
    ids: HashMap<(Vec<i32>, i32), u32>,
    next_id: u32,
    items: HashMap<u32, Item>,
    window: HWND,
    picture_area: Option<Area>,
    acted: bool,
    slow: HashSet<isize>,
    warmed: HashSet<isize>,
    deadline: Instant,
}

impl Session {
    fn open(watch: Arc<Watch>) -> Result<Self> {
        unsafe {
            let automation: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                .context("Windows screen reading is not available")?;
            let timeouts = automation.cast::<IUIAutomation2>().ok();
            if let Some(t) = &timeouts {
                t.SetConnectionTimeout(PATTERN_LIMIT_MS)?;
                t.SetTransactionTimeout(PATTERN_LIMIT_MS)?;
            }
            let cache = automation.CreateCacheRequest()?;
            for property in [
                UIA_ControlTypePropertyId,
                UIA_NamePropertyId,
                UIA_HelpTextPropertyId,
                UIA_BoundingRectanglePropertyId,
                UIA_IsEnabledPropertyId,
                UIA_HasKeyboardFocusPropertyId,
                UIA_IsKeyboardFocusablePropertyId,
                UIA_IsPasswordPropertyId,
                UIA_IsOffscreenPropertyId,
                UIA_RuntimeIdPropertyId,
                UIA_IsInvokePatternAvailablePropertyId,
                UIA_SelectionItemIsSelectedPropertyId,
                UIA_ToggleToggleStatePropertyId,
            ] {
                cache.AddProperty(property)?;
            }
            let controls = automation.ControlViewCondition()?;
            let visible = automation.CreatePropertyCondition(UIA_IsOffscreenPropertyId, &VARIANT::from(false))?;
            let mut kinds = automation.CreatePropertyCondition(UIA_IsKeyboardFocusablePropertyId, &VARIANT::from(true))?;
            for kind in INTERACTIVE.iter().map(|(kind, _)| *kind).chain([UIA_TextControlTypeId, UIA_ImageControlTypeId]) {
                let one = automation.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(kind.0))?;
                kinds = automation.CreateOrCondition(&one, &kinds)?;
            }
            let wanted = automation.CreateAndCondition(&controls, &automation.CreateAndCondition(&visible, &kinds)?)?;
            Ok(Self {
                automation,
                timeouts,
                cache,
                wanted,
                controls,
                watch,
                ids: HashMap::new(),
                next_id: 1,
                items: HashMap::new(),
                window: HWND::default(),
                picture_area: None,
                acted: false,
                slow: HashSet::new(),
                warmed: HashSet::new(),
                deadline: Instant::now(),
            })
        }
    }

    fn limit_calls(&self, milliseconds: u32) {
        if let Some(t) = &self.timeouts {
            let _ = unsafe { t.SetTransactionTimeout(milliseconds.max(50)) };
        }
    }

    fn look(&mut self, picture: bool) -> Result<View> {
        let started = Instant::now();
        let target = active_window()?;
        self.window = target;
        self.acted = false;
        let private = fenced(target);
        let shown_title = if private { "private window".to_string() } else { title(target) };
        let mut view = View { app: app_name(target), title: shown_title, windows: other_windows(target), ..View::default() };
        self.items.clear();
        if protection(target).is_none() {
            self.limit_calls(BULK_LIMIT_MS);
            let mut found = self.read_roots(target, started, &mut view.truncated);
            let class = class_name(target);
            let browser = class.starts_with("Chrome_WidgetWin") || class == "MozillaWindowClass";
            if browser && self.warmed.insert(target.0 as isize) && found.len() < 25 && started.elapsed() < Duration::from_millis(700) {
                std::thread::sleep(Duration::from_millis(350));
                found = self.read_roots(target, started, &mut view.truncated);
            }
            self.limit_calls(PATTERN_LIMIT_MS);
            view.elements = self.keep_useful(found, started, &mut view.truncated);
        }
        if picture {
            self.picture_area = None;
        }
        if picture && !normal_windows().any(|w| shown(w) && fenced(w)) {
            let shot = picture_of(monitor_of_window(target)?)?;
            self.picture_area = Some(shot.area);
            view.picture = Some(shot);
        }
        Ok(view)
    }

    fn read_roots(&mut self, target: HWND, started: Instant, truncated: &mut bool) -> Vec<Found> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        for root in roots_of(target) {
            if started.elapsed() >= LOOK_LIMIT {
                *truncated = true;
                break;
            }
            let Some(frame) = visible_area(root) else { continue };
            self.read_root(root, started, truncated, &mut |session, element| {
                if let Some(one) = session.describe(element, root, frame)
                    && seen.insert(one.shown.id)
                {
                    found.push(one);
                }
            });
        }
        found
    }

    fn read_root(&mut self, root: HWND, started: Instant, truncated: &mut bool, each: &mut dyn FnMut(&mut Self, IUIAutomationElement)) {
        let key = root.0 as isize;
        let Ok(top) = (unsafe { self.automation.ElementFromHandleBuildCache(root, &self.cache) }) else {
            *truncated = true;
            return;
        };
        if !self.slow.contains(&key) {
            match unsafe { top.FindAllBuildCache(TreeScope_Descendants, &self.wanted, &self.cache) } {
                Ok(all) => {
                    let count = unsafe { all.Length() }.unwrap_or(0);
                    *truncated |= count > MAX_SCANNED;
                    for i in 0..count.min(MAX_SCANNED) {
                        if let Ok(element) = unsafe { all.GetElement(i) } {
                            each(self, element);
                        }
                    }
                    return;
                }
                Err(_) => {
                    self.slow.insert(key);
                }
            }
        }
        let mut waiting = VecDeque::from([top]);
        while let Some(parent) = waiting.pop_front() {
            let left = LOOK_LIMIT.saturating_sub(started.elapsed()).as_millis() as u32;
            if left < 30 {
                *truncated = true;
                return;
            }
            self.limit_calls(left);
            let Ok(children) = (unsafe { parent.FindAllBuildCache(TreeScope_Children, &self.controls, &self.cache) }) else {
                *truncated = true;
                continue;
            };
            for i in 0..unsafe { children.Length() }.unwrap_or(0) {
                let Ok(child) = (unsafe { children.GetElement(i) }) else { continue };
                if unsafe { child.CachedIsOffscreen() }.is_ok_and(|o| o.as_bool()) {
                    continue;
                }
                waiting.push_back(child.clone());
                each(self, child);
            }
        }
    }

    fn describe(&mut self, element: IUIAutomationElement, root: HWND, frame: Area) -> Option<Found> {
        unsafe {
            let area = overlap(area_of(element.CachedBoundingRectangle().ok()?), frame)?;
            if area.width < 3 || area.height < 3 {
                return None;
            }
            let kind = element.CachedControlType().ok()?;
            let name = cached_name(&element);
            let role = INTERACTIVE.iter().find(|(k, _)| *k == kind).map(|(_, role)| *role);
            let focusable = element.CachedIsKeyboardFocusable().is_ok_and(|v| v.as_bool());
            let invokable = flag(&element, UIA_IsInvokePatternAvailablePropertyId);
            let (role, interactive) = match role {
                Some(role) => (role, true),
                None if kind == UIA_TextControlTypeId && !invokable => ("text", false),
                None if kind == UIA_ImageControlTypeId && !invokable && !focusable => ("image", false),
                None if invokable && !name.is_empty() => ("button", true),
                None if focusable && !name.is_empty() && share_of(area, frame) < 0.8 => ("item", true),
                None => return None,
            };
            if !interactive && name.is_empty() {
                return None;
            }
            let secret = element.CachedIsPassword().is_ok_and(|v| v.as_bool());
            let pressed =
                element.GetCachedPropertyValue(UIA_ToggleToggleStatePropertyId).ok().and_then(|v| i32::try_from(&v).ok()) == Some(1);
            let shown = Element {
                id: self.id_for(&element, kind),
                role: role.into(),
                name: name.clone(),
                value: None,
                area,
                enabled: element.CachedIsEnabled().is_ok_and(|v| v.as_bool()),
                focused: element.CachedHasKeyboardFocus().is_ok_and(|v| v.as_bool()),
                selected: pressed || flag(&element, UIA_SelectionItemIsSelectedPropertyId),
                secret,
            };
            Some(Found { item: Item { element, root, kind, name, secret }, shown, interactive })
        }
    }

    fn id_for(&mut self, element: &IUIAutomationElement, kind: UIA_CONTROLTYPE_ID) -> u32 {
        let known = runtime_id(element).map(|r| (r, kind.0));
        if let Some(id) = known.as_ref().and_then(|k| self.ids.get(k)) {
            return *id;
        }
        let id = self.next_id;
        self.next_id += 1;
        if let Some(key) = known {
            self.ids.insert(key, id);
        }
        id
    }

    fn keep_useful(&mut self, found: Vec<Found>, started: Instant, truncated: &mut bool) -> Vec<Element> {
        let controls: Vec<(Area, String)> =
            found.iter().filter(|f| f.interactive).map(|f| (f.shown.area, f.shown.name.to_lowercase())).collect();
        let repeats = |f: &Found| {
            let name = f.shown.name.to_lowercase();
            controls.iter().any(|(area, label)| contains(*area, f.shown.area) && label.contains(&name))
        };
        let (mut interactive, mut texts) = (0, 0);
        let total = found.iter().filter(|f| f.interactive).count();
        let room_for_text = MAX_ELEMENTS - total.min(MAX_INTERACTIVE);
        let mut kept = Vec::new();
        for one in found {
            let fits = if one.shown.focused {
                true
            } else if one.interactive {
                interactive += 1;
                interactive <= MAX_INTERACTIVE
            } else if repeats(&one) {
                continue;
            } else {
                texts += 1;
                texts <= room_for_text
            };
            if fits && kept.len() < MAX_ELEMENTS {
                kept.push(one);
            } else {
                *truncated = true;
            }
        }
        kept.into_iter()
            .map(|mut one| {
                if !one.item.secret && VALUED.contains(&one.item.kind) {
                    if started.elapsed() < LOOK_LIMIT {
                        one.shown.value = read_value(&one.item).filter(|v| *v != one.shown.name);
                    } else {
                        *truncated = true;
                    }
                }
                self.items.insert(one.shown.id, one.item);
                one.shown
            })
            .collect()
    }

    fn check(&self) -> Result<()> {
        let patience = Instant::now() + MOUSE_WAIT;
        loop {
            match self.watch.interrupt() {
                Some(Interrupt::Escape) => bail!("stopped because Escape was pressed"),
                Some(Interrupt::Mouse) => bail!("stopped because you took over"),
                None => {}
            }
            if Instant::now() >= self.deadline {
                bail!("it took too long");
            }
            if !self.watch.mouse_moving() {
                return Ok(());
            }
            if Instant::now() >= patience {
                bail!("you are using the mouse, so I did nothing");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn wait_for_panel(&self) -> Result<()> {
        let patience = Instant::now() + PANEL_WAIT;
        while self.watch.typing_in_panel() && panel_in_front() {
            if Instant::now() >= patience {
                bail!("you are still typing, so I did nothing");
            }
            self.pause(Duration::from_millis(50))?;
        }
        Ok(())
    }

    fn pause(&self, time: Duration) -> Result<()> {
        let end = Instant::now() + time;
        loop {
            self.check()?;
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(());
            }
            std::thread::sleep(left.min(Duration::from_millis(10)));
        }
    }

    fn fresh(&self, id: u32) -> Result<(Item, Area)> {
        let item = self.items.get(&id).cloned().context("that item is not in the last look; look again")?;
        if !unsafe { IsWindow(Some(item.root)) }.as_bool() {
            bail!("the window with \"{}\" has closed", item.name);
        }
        let gone = || anyhow!("\"{}\" is no longer on the screen; look again", item.name);
        let now = unsafe { item.element.BuildUpdatedCache(&self.cache) }.map_err(|_| gone())?;
        if unsafe { now.CachedIsOffscreen() }.is_ok_and(|v| v.as_bool()) {
            return Err(gone());
        }
        let name = cached_name(&now);
        if name != item.name {
            bail!("\"{}\" has changed to \"{name}\"; look again", item.name);
        }
        let frame = visible_area(item.root).ok_or_else(gone)?;
        let area = unsafe { now.CachedBoundingRectangle() }.ok().and_then(|r| overlap(area_of(r), frame)).ok_or_else(gone)?;
        Ok((item, area))
    }

    fn act(&mut self, action: &Action) -> Result<()> {
        self.check()?;
        self.wait_for_panel()?;
        let resting = pointer().filter(|p| own_window_at(*p));
        let panel = foreground().filter(|w| is_own(*w) && resting.is_some());
        let result = match action {
            Action::Click { target, button, count } => self.click(*target, *button, (*count).clamp(1, 3)),
            Action::Type { text, target, replace } => self.write(text, *target, *replace),
            Action::Keys(keys) => self.press(keys),
            Action::Scroll { target, amount } => self.scroll(*target, *amount),
            Action::Drag { from, to } => self.drag(*from, *to),
            Action::Focus(name) => self.focus(name),
        };
        self.acted = true;
        if let Some(place) = resting
            && !self.watch.mouse_moving()
            && pointer() != Some(place)
        {
            let _ = move_mouse(place);
        }
        if let Some(panel) = panel {
            self.give_back(panel);
        }
        result
    }

    fn give_back(&mut self, panel: HWND) {
        std::thread::sleep(Duration::from_millis(120));
        let Some(front) = foreground().filter(|w| !is_own(*w)) else { return };
        if pointer_on_panel() && !is_popup(front) && roots_of(front).len() == 1 {
            self.window = front;
            let _ = unsafe { SetForegroundWindow(panel) };
        }
    }

    fn click(&self, target: Target, button: Button, count: u8) -> Result<()> {
        let Target::Element(id) = target else {
            return self.press_mouse(self.point_of(target)?, None, button, count);
        };
        let (item, area) = self.fresh(id)?;
        allow(item.root)?;
        if !unsafe { item.element.CurrentIsEnabled() }.is_ok_and(|v| v.as_bool()) {
            bail!("\"{}\" is switched off right now", item.name);
        }
        if !unsafe { IsWindowEnabled(item.root) }.as_bool() {
            bail!("another dialog has to be answered first");
        }
        if button == Button::Left && count == 1 && click_by_pattern(&item)? {
            return Ok(());
        }
        self.bring_front(item.root)?;
        self.press_item(&item, area, button, count)
    }

    fn point_of(&self, target: Target) -> Result<POINT> {
        match target {
            Target::Element(id) => {
                let (item, area) = self.fresh(id)?;
                Ok(click_point(&item.element, area))
            }
            Target::Point { x, y } => {
                let area = self.picture_area.context("there is no picture of the screen to point at; look with a picture first")?;
                if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                    bail!("that point is outside the picture");
                }
                let along = |start: i32, size: i32, part: f32| start + ((part * size as f32) as i32).min(size - 1);
                Ok(POINT { x: along(area.x, area.width, x), y: along(area.y, area.height, y) })
            }
        }
    }

    fn owner_of(&self, target: Target) -> Option<HWND> {
        match target {
            Target::Element(id) => self.items.get(&id).map(|i| i.root),
            Target::Point { .. } => None,
        }
    }

    fn uncovered(&self, item: &Item, point: POINT) -> Result<()> {
        let Some(hit) = window_at(point).filter(|hit| *hit != item.root && !is_own(*hit)) else { return Ok(()) };
        if is_popup(hit) && same_family(item.root, hit) && self.is_dropdown_option(item) {
            return Ok(());
        }
        let same = unsafe {
            self.automation.ElementFromPoint(point).is_ok_and(|under| {
                self.automation.CompareElements(&under, &item.element).is_ok_and(|v| v.as_bool())
                    || under.CurrentName().is_ok_and(|n| !item.name.is_empty() && tidy(&n.to_string(), MAX_NAME) == item.name)
            })
        };
        if !same {
            bail!("something else covers \"{}\" right now", item.name);
        }
        Ok(())
    }

    fn is_dropdown_option(&self, item: &Item) -> bool {
        if item.kind != UIA_ListItemControlTypeId {
            return false;
        }
        let Ok(walker) = (unsafe { self.automation.ControlViewWalker() }) else { return false };
        let above = |element: &IUIAutomationElement| unsafe { walker.GetParentElement(element) }.ok();
        std::iter::successors(above(&item.element), above)
            .take(3)
            .any(|e| unsafe { e.CurrentControlType() }.is_ok_and(|kind| kind == UIA_ComboBoxControlTypeId))
    }

    fn press_item(&self, item: &Item, area: Area, button: Button, count: u8) -> Result<()> {
        let point = click_point(&item.element, area);
        self.uncovered(item, point)?;
        self.press_mouse(point, Some(item.root), button, count)
    }

    fn press_mouse(&self, point: POINT, owner: Option<HWND>, button: Button, count: u8) -> Result<()> {
        let _aside = reach(point, owner)?;
        self.check()?;
        move_mouse(point)?;
        self.pause(Duration::from_millis(15))?;
        for round in 0..count {
            if round > 0 {
                std::thread::sleep(Duration::from_millis(40));
            }
            let mut held = Held::default();
            held.button(button)?;
            std::thread::sleep(Duration::from_millis(20));
            held.release()?;
        }
        Ok(())
    }

    fn receiver(&self) -> Result<HWND> {
        let known = !self.window.is_invalid() && unsafe { IsWindow(Some(self.window)) }.as_bool();
        let window = match foreground() {
            Some(front) if !is_own(front) && (self.acted || !known || same_family(front, self.window)) => front,
            _ if known => {
                self.bring_front(self.window)?;
                self.window
            }
            _ => bail!("no app window is active"),
        };
        allow(window)?;
        Ok(window)
    }

    fn bring_front(&self, window: HWND) -> Result<()> {
        allow(window)?;
        let popup = is_popup(window);
        let in_front = || foreground().is_some_and(|f| same_family(f, window) && (popup || root_owner(f) == root_owner(window)));
        if in_front() {
            return Ok(());
        }
        self.check()?;
        unsafe {
            if IsIconic(window).as_bool() {
                let _ = ShowWindowAsync(window, SW_RESTORE);
                self.pause(Duration::from_millis(150))?;
            }
            SendInput(&[mouse_event(MOUSE_EVENT_FLAGS(0), 0, 0, 0)], size_of::<INPUT>() as i32);
            let latest = GetLastActivePopup(window);
            let _ = SetForegroundWindow(if latest.is_invalid() { window } else { latest });
        }
        let end = Instant::now() + Duration::from_millis(600);
        while !in_front() {
            if Instant::now() >= end {
                bail!("Windows did not let me bring \"{}\" to the front", title(window));
            }
            self.pause(Duration::from_millis(15))?;
        }
        Ok(())
    }

    fn refuse_secret(&self) -> Result<()> {
        let secret = unsafe { self.automation.GetFocusedElement().and_then(|e| e.CurrentIsPassword()) };
        if secret.is_ok_and(|s| s.as_bool()) {
            bail!("that is a password field; please fill it in yourself");
        }
        Ok(())
    }

    fn write(&self, text: &str, target: Option<Target>, replace: bool) -> Result<()> {
        let window = match target {
            Some(Target::Element(id)) => {
                let (item, area) = self.fresh(id)?;
                if item.secret || unsafe { item.element.CurrentIsPassword() }.is_ok_and(|v| v.as_bool()) {
                    bail!("that is a password field; please fill it in yourself");
                }
                if !unsafe { item.element.CurrentIsEnabled() }.is_ok_and(|v| v.as_bool()) {
                    bail!("\"{}\" is switched off right now", item.name);
                }
                self.bring_front(item.root)?;
                let has_focus = || unsafe { item.element.CurrentHasKeyboardFocus() }.is_ok_and(|v| v.as_bool());
                if !has_focus() {
                    let _ = unsafe { item.element.SetFocus() };
                    self.pause(Duration::from_millis(30))?;
                }
                if !has_focus() {
                    self.press_item(&item, area, Button::Left, 1)?;
                    self.pause(Duration::from_millis(60))?;
                }
                item.root
            }
            Some(point) => {
                self.press_mouse(self.point_of(point)?, None, Button::Left, 1)?;
                self.pause(Duration::from_millis(80))?;
                foreground().context("no app window is active")?
            }
            None => self.receiver()?,
        };
        allow(window)?;
        self.refuse_secret()?;
        self.wait_for_free_keys()?;
        if replace {
            self.select_all()?;
            if text.is_empty() {
                return tap(&[], VK_DELETE);
            }
        }
        self.type_text(text, window)
    }

    fn select_all(&self) -> Result<()> {
        let selected = unsafe {
            self.automation
                .GetFocusedElement()
                .and_then(|e| e.GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId))
                .and_then(|p| p.DocumentRange())
                .and_then(|r| r.Select())
        };
        if selected.is_err() {
            tap(&[VK_CONTROL], VK_A)?;
        }
        self.pause(Duration::from_millis(30))
    }

    fn type_batch(&self, batch: &mut Vec<INPUT>, window: HWND) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        self.check()?;
        if !foreground().is_some_and(|f| same_family(f, window)) {
            bail!("another window came to the front while I was typing");
        }
        send(batch)?;
        batch.clear();
        std::thread::sleep(Duration::from_millis(6));
        Ok(())
    }

    fn type_text(&self, text: &str, window: HWND) -> Result<()> {
        let kind = unsafe { self.automation.GetFocusedElement().and_then(|e| e.CurrentControlType()) };
        let line_break: &[VIRTUAL_KEY] = if kind == Ok(UIA_DocumentControlTypeId) { &[] } else { &[VK_SHIFT] };
        let mut batch = Vec::new();
        let from = self.caret_offset();
        let mut typed = 0;
        for c in text.chars().filter(|c| *c != '\r') {
            match c {
                '\n' => {
                    self.type_batch(&mut batch, window)?;
                    self.check()?;
                    tap(line_break, VK_RETURN)?;
                }
                '\t' => {
                    self.type_batch(&mut batch, window)?;
                    tap(&[], VK_TAB)?;
                    self.pause(Duration::from_millis(40))?;
                    self.refuse_secret()?;
                }
                _ => {
                    for unit in c.encode_utf16(&mut [0; 2]) {
                        batch.push(unicode_event(*unit, false));
                        batch.push(unicode_event(*unit, true));
                    }
                    if batch.len() >= 60 {
                        self.type_batch(&mut batch, window)?;
                    }
                }
            }
            typed += 1;
            if typed % TYPED_AT_ONCE == 0 {
                self.type_batch(&mut batch, window)?;
                self.let_text_arrive(from, typed)?;
            }
        }
        self.type_batch(&mut batch, window)?;
        self.let_text_arrive(from, typed)
    }

    fn caret_offset(&self) -> Option<usize> {
        const WHOLE_TEXT: i32 = -10_000_000;
        unsafe {
            let focused = self.automation.GetFocusedElement().ok()?;
            let offset = focused
                .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
                .and_then(|p| p.GetSelection())
                .and_then(|s| s.GetElement(0))
                .and_then(|r| r.MoveEndpointByUnit(TextPatternRangeEndpoint_Start, TextUnit_Character, WHOLE_TEXT));
            if let Ok(moved) = offset {
                return Some(moved.unsigned_abs() as usize);
            }
            let value = focused.GetCurrentPropertyValue(UIA_ValueValuePropertyId).ok()?;
            BSTR::try_from(&value).ok().filter(|v| !v.is_empty()).map(|v| v.len())
        }
    }

    fn let_text_arrive(&self, from: Option<usize>, typed: usize) -> Result<()> {
        let patience = Duration::from_millis(if typed < TYPED_AT_ONCE { 90 } else { 250 });
        let Some(from) = from else { return self.pause(Duration::from_millis(typed.min(TYPED_AT_ONCE) as u64 * 3)) };
        let mut last = None;
        let mut progressed = Instant::now();
        while progressed.elapsed() < patience {
            let now = self.caret_offset();
            if now.is_none_or(|n| n >= from + typed) {
                return Ok(());
            }
            if now != last {
                last = now;
                progressed = Instant::now();
            }
            self.pause(Duration::from_millis(10))?;
        }
        Ok(())
    }

    fn wait_for_free_keys(&self) -> Result<()> {
        let held = || [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].iter().any(|k| unsafe { GetAsyncKeyState(i32::from(k.0)) } < 0);
        let end = Instant::now() + Duration::from_millis(1500);
        while held() {
            if Instant::now() >= end {
                bail!("a Ctrl, Shift, Alt or Windows key is being held down");
            }
            self.pause(Duration::from_millis(20))?;
        }
        Ok(())
    }

    fn press(&self, keys: &str) -> Result<()> {
        let combo = Combo::parse(keys)?;
        combo.allowed()?;
        let window = self.receiver()?;
        if combo.closes_window() && DESKTOP_CLASSES.contains(&class_name(window).as_str()) {
            bail!("that would open the shutdown window, so I will not press it");
        }
        if combo.enters_text() {
            self.refuse_secret()?;
        }
        self.wait_for_free_keys()?;
        self.check()?;
        tap(&combo.modifiers, combo.key)
    }

    fn scroll(&self, target: Option<Target>, amount: i32) -> Result<()> {
        let (point, owner) = match target {
            Some(target) => (self.point_of(target)?, self.owner_of(target)),
            None => {
                let window = self.receiver()?;
                (centre(visible_area(window).context("the window is not on the screen")?), Some(window))
            }
        };
        if let Some(owner) = owner {
            self.bring_front(owner)?;
        }
        let _aside = reach(point, owner)?;
        self.check()?;
        move_mouse(point)?;
        self.pause(Duration::from_millis(15))?;
        let step = WHEEL_DELTA as i32 * amount.signum();
        for _ in 0..amount.unsigned_abs().min(50) {
            self.check()?;
            send(&[mouse_event(MOUSEEVENTF_WHEEL, 0, 0, step as u32)])?;
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }

    fn drag(&self, from: Target, to: Target) -> Result<()> {
        const STEPS: i32 = 16;
        if let Some(owner) = self.owner_of(from) {
            self.bring_front(owner)?;
        }
        let (start, end) = (self.point_of(from)?, self.point_of(to)?);
        let _start_aside = reach(start, self.owner_of(from))?;
        let _end_aside = reach(end, None)?;
        self.check()?;
        move_mouse(start)?;
        self.pause(Duration::from_millis(40))?;
        let steady = |time: u64| {
            if self.watch.mouse_moving() {
                bail!("you moved the mouse, so I let go");
            }
            self.pause(Duration::from_millis(time))
        };
        let mut held = Held::default();
        held.button(Button::Left)?;
        steady(80)?;
        for i in 1..=STEPS {
            let along = |a: i32, b: i32| a + (b - a) * i / STEPS;
            move_mouse(POINT { x: along(start.x, end.x), y: along(start.y, end.y) })?;
            steady(12)?;
        }
        steady(80)?;
        held.release()
    }

    fn focus(&mut self, name: &str) -> Result<()> {
        let wanted = name.trim().to_lowercase();
        if wanted.is_empty() {
            bail!("no window name was given");
        }
        let windows: Vec<(HWND, String)> = normal_windows().map(|w| (w, title(w).to_lowercase())).collect();
        let window = windows
            .iter()
            .find(|(_, t)| *t == wanted)
            .or_else(|| windows.iter().find(|(_, t)| t.contains(&wanted)))
            .or_else(|| windows.iter().find(|(w, _)| app_name(*w).to_lowercase() == wanted))
            .map(|(w, _)| *w)
            .with_context(|| format!("there is no open window called \"{name}\""))?;
        self.bring_front(window)?;
        self.window = window;
        Ok(())
    }

    fn locate(&self, target: Target) -> Result<Area> {
        if let Target::Element(id) = target {
            return Ok(self.fresh(id)?.1);
        }
        let point = self.point_of(target)?;
        Ok(Area { x: point.x - 24, y: point.y - 24, width: 48, height: 48 })
    }

    fn settle(&self, limit: Duration) {
        const QUIET: Duration = Duration::from_millis(180);
        const UNCHANGED: Duration = Duration::from_millis(350);
        let started = Instant::now();
        let window = foreground().filter(|w| !is_own(*w)).unwrap_or(self.window);
        let Ok(monitor) = monitor_of_window(window) else { return };
        let mut last = Glance::take(monitor);
        let (mut quiet_since, mut changed) = (started, false);
        while started.elapsed() < limit && self.watch.interrupt().is_none() {
            std::thread::sleep(Duration::from_millis(45).min(limit.saturating_sub(started.elapsed())));
            let next = Glance::take(monitor);
            let differs = matches!((&last, &next), (Some(a), Some(b)) if a.differs(b));
            last = next;
            if differs || busy_cursor() {
                changed = true;
                quiet_since = Instant::now();
            } else if quiet_since.elapsed() >= if changed { QUIET } else { UNCHANGED } {
                return;
            }
        }
    }
}

const NOT_DONE: &[u32] = &[UIA_E_NOTSUPPORTED, UIA_E_INVALIDOPERATION, 0x80004001, 0x80004002];

const INTERACTIVE: &[(UIA_CONTROLTYPE_ID, &str)] = &[
    (UIA_ButtonControlTypeId, "button"),
    (UIA_SplitButtonControlTypeId, "button"),
    (UIA_EditControlTypeId, "text field"),
    (UIA_DocumentControlTypeId, "document"),
    (UIA_CheckBoxControlTypeId, "checkbox"),
    (UIA_RadioButtonControlTypeId, "radio button"),
    (UIA_ComboBoxControlTypeId, "dropdown"),
    (UIA_HyperlinkControlTypeId, "link"),
    (UIA_ListItemControlTypeId, "list item"),
    (UIA_DataItemControlTypeId, "cell"),
    (UIA_HeaderItemControlTypeId, "column header"),
    (UIA_TreeItemControlTypeId, "tree item"),
    (UIA_MenuItemControlTypeId, "menu item"),
    (UIA_TabItemControlTypeId, "tab"),
    (UIA_SliderControlTypeId, "slider"),
    (UIA_SpinnerControlTypeId, "number field"),
];

const VALUED: &[UIA_CONTROLTYPE_ID] = &[
    UIA_EditControlTypeId,
    UIA_DocumentControlTypeId,
    UIA_ComboBoxControlTypeId,
    UIA_SpinnerControlTypeId,
    UIA_SliderControlTypeId,
    UIA_DataItemControlTypeId,
];

fn click_by_pattern(item: &Item) -> Result<bool> {
    let element = &item.element;
    let kind = item.kind;
    let outcome = unsafe {
        if [UIA_ButtonControlTypeId, UIA_HyperlinkControlTypeId, UIA_SplitButtonControlTypeId].contains(&kind) {
            element.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).map(|p| p.Invoke())
        } else if kind == UIA_CheckBoxControlTypeId {
            element.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId).map(|p| p.Toggle())
        } else if [UIA_RadioButtonControlTypeId, UIA_TabItemControlTypeId].contains(&kind) {
            element.GetCurrentPatternAs::<IUIAutomationSelectionItemPattern>(UIA_SelectionItemPatternId).map(|p| p.Select())
        } else if kind == UIA_ComboBoxControlTypeId {
            element
                .GetCurrentPatternAs::<IUIAutomationExpandCollapsePattern>(UIA_ExpandCollapsePatternId)
                .map(|p| if p.CurrentExpandCollapseState()? == ExpandCollapseState_Expanded { p.Collapse() } else { p.Expand() })
        } else {
            return Ok(false);
        }
    };
    let Ok(outcome) = outcome else { return Ok(false) };
    match outcome.map_err(|e| (e.code().0 as u32, e)) {
        Ok(()) | Err((UIA_E_TIMEOUT, _)) => Ok(true),
        Err((code, _)) if NOT_DONE.contains(&code) => Ok(false),
        Err((_, error)) => bail!("\"{}\" did not react: {}", item.name, error.message()),
    }
}

fn reach(point: POINT, owner: Option<HWND>) -> Result<Aside> {
    let aside = Aside::clear(point);
    let hit = window_at(point).context("there is nothing at that place")?;
    if owner.is_some_and(|o| o != hit && !(is_popup(hit) && same_family(o, hit))) {
        bail!("another window (\"{}\") covers that place", title(hit));
    }
    allow(hit)?;
    Ok(aside)
}

fn cached_name(element: &IUIAutomationElement) -> String {
    let name = tidy(&unsafe { element.CachedName() }.unwrap_or_default().to_string(), MAX_NAME);
    if name.is_empty() { tidy(&unsafe { element.CachedHelpText() }.unwrap_or_default().to_string(), MAX_NAME) } else { name }
}

fn read_value(item: &Item) -> Option<String> {
    let value = unsafe { item.element.GetCurrentPropertyValue(UIA_ValueValuePropertyId) }.ok().and_then(|v| BSTR::try_from(&v).ok());
    let text = value.map(|v| tidy(&v.to_string(), MAX_VALUE)).filter(|v| !v.is_empty());
    if text.is_some() || ![UIA_EditControlTypeId, UIA_DocumentControlTypeId].contains(&item.kind) {
        return text;
    }
    let content = unsafe {
        item.element
            .GetCurrentPatternAs::<IUIAutomationTextPattern>(UIA_TextPatternId)
            .and_then(|p| p.DocumentRange())
            .and_then(|r| r.GetText(MAX_VALUE as i32 * 2))
    };
    content.ok().map(|t| tidy(&t.to_string(), MAX_VALUE)).filter(|t| !t.is_empty())
}

fn flag(element: &IUIAutomationElement, property: UIA_PROPERTY_ID) -> bool {
    unsafe { element.GetCachedPropertyValue(property) }.ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false)
}

fn runtime_id(element: &IUIAutomationElement) -> Option<Vec<i32>> {
    unsafe {
        let array = element.GetRuntimeId().ok()?;
        if array.is_null() {
            return None;
        }
        let read = || {
            let (low, high) = (SafeArrayGetLBound(array, 1).ok()?, SafeArrayGetUBound(array, 1).ok()?);
            (low..=high)
                .map(|i| {
                    let mut part = 0i32;
                    SafeArrayGetElement(array, &i, (&raw mut part).cast()).ok().map(|_| part)
                })
                .collect::<Option<Vec<i32>>>()
        };
        let id = read();
        let _ = SafeArrayDestroy(array);
        id.filter(|v| !v.is_empty())
    }
}

fn tidy(text: &str, limit: usize) -> String {
    let invisible = |c: char| c.is_control() || matches!(c, '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{E000}'..='\u{F8FF}' | '\u{FFFC}');
    let clean: String = text.chars().map(|c| if c.is_whitespace() { ' ' } else { c }).filter(|c| !invisible(*c)).collect();
    let mut out = String::new();
    for word in clean.split_whitespace() {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if let Some((cut, _)) = out.char_indices().nth(limit) {
        out.truncate(cut);
        out.push('…');
    }
    out
}

fn area_of(rect: RECT) -> Area {
    Area { x: rect.left, y: rect.top, width: rect.right - rect.left, height: rect.bottom - rect.top }
}

fn overlap(area: Area, frame: Area) -> Option<Area> {
    let (x, y) = (area.x.max(frame.x), area.y.max(frame.y));
    let right = area.x.saturating_add(area.width).min(frame.x + frame.width);
    let bottom = area.y.saturating_add(area.height).min(frame.y + frame.height);
    (right > x && bottom > y).then(|| Area { x, y, width: right - x, height: bottom - y })
}

fn contains(outer: Area, inner: Area) -> bool {
    inner.x >= outer.x - 2
        && inner.y >= outer.y - 2
        && inner.x + inner.width <= outer.x + outer.width + 2
        && inner.y + inner.height <= outer.y + outer.height + 2
}

fn share_of(area: Area, frame: Area) -> f32 {
    (area.width as f32 * area.height as f32) / (frame.width as f32 * frame.height as f32).max(1.0)
}

fn centre(area: Area) -> POINT {
    POINT { x: area.x + area.width / 2, y: area.y + area.height / 2 }
}

fn click_point(element: &IUIAutomationElement, area: Area) -> POINT {
    let mut point = POINT::default();
    let given = unsafe { element.GetClickablePoint(&mut point) }.is_ok_and(|v| v.as_bool());
    if given && overlap(Area { x: point.x, y: point.y, width: 1, height: 1 }, area).is_some() { point } else { centre(area) }
}

fn desktop_area() -> Area {
    let metric = |index| unsafe { GetSystemMetrics(index) };
    Area {
        x: metric(SM_XVIRTUALSCREEN),
        y: metric(SM_YVIRTUALSCREEN),
        width: metric(SM_CXVIRTUALSCREEN),
        height: metric(SM_CYVIRTUALSCREEN),
    }
}

fn window_area(window: HWND) -> Option<Area> {
    let mut rect = RECT::default();
    unsafe { GetWindowRect(window, &mut rect) }.ok()?;
    Some(area_of(rect)).filter(|a| a.width > 0 && a.height > 0)
}

fn visible_area(window: HWND) -> Option<Area> {
    overlap(window_area(window)?, desktop_area())
}

fn monitor_area(monitor: HMONITOR) -> Result<Area> {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if !unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool() {
        bail!("the screen could not be found");
    }
    Ok(area_of(info.rcMonitor))
}

fn monitor_of_window(window: HWND) -> Result<Area> {
    monitor_area(unsafe {
        if window.is_invalid() {
            MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
        }
    })
}

fn class_name(window: HWND) -> String {
    let mut buffer = [0u16; 128];
    let length = unsafe { GetClassNameW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..length])
}

fn title(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    let length = unsafe { GetWindowTextW(window, &mut buffer) }.max(0) as usize;
    tidy(&String::from_utf16_lossy(&buffer[..length]), MAX_NAME)
}

fn app_name(window: HWND) -> String {
    let host = window_process(window);
    let mut image = process_image(host).unwrap_or_default();
    if image.eq_ignore_ascii_case(FRAME_HOST)
        && let Some(inner) = child_windows(window).into_iter().map(window_process).find(|p| *p != host).and_then(process_image)
    {
        image = inner;
    }
    image.rsplit_once('.').map_or(image.clone(), |(stem, _)| stem.to_owned())
}

fn root_of(window: HWND) -> HWND {
    unsafe { GetAncestor(window, GA_ROOT) }
}

fn root_owner(window: HWND) -> HWND {
    unsafe { GetAncestor(window, GA_ROOTOWNER) }
}

fn foreground() -> Option<HWND> {
    let window = unsafe { GetForegroundWindow() };
    (!window.is_invalid()).then(|| root_of(window)).filter(|w| !w.is_invalid())
}

fn window_at(point: POINT) -> Option<HWND> {
    let window = unsafe { WindowFromPoint(point) };
    (!window.is_invalid()).then(|| root_of(window)).filter(|w| !w.is_invalid())
}

fn is_popup(window: HWND) -> bool {
    let style = unsafe { GetWindowLongW(window, GWL_STYLE) } as u32;
    style & WS_POPUP.0 != 0 && style & WS_CAPTION.0 != WS_CAPTION.0
}

fn same_family(a: HWND, b: HWND) -> bool {
    a == b
        || root_owner(a) == root_owner(b)
        || window_process(a) == window_process(b)
            && (is_popup(a) || is_popup(b))
            && ![a, b].iter().any(|w| DESKTOP_CLASSES.contains(&class_name(*w).as_str()))
}

fn shown(window: HWND) -> bool {
    let visible = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    visible && cloaked(window) == 0 && window_area(window).is_some()
}

fn normal_windows() -> impl Iterator<Item = HWND> {
    top_level_windows().into_iter().filter(|w| {
        let extended = unsafe { GetWindowLongW(*w, GWL_EXSTYLE) } as u32;
        let owned = unsafe { GetWindow(*w, GW_OWNER) }.is_ok_and(|o| !o.is_invalid());
        unsafe { IsWindowVisible(*w) }.as_bool()
            && !is_own(*w)
            && (extended & WS_EX_APPWINDOW.0 != 0 || !owned && extended & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) == 0)
            && cloaked(*w) == 0
            && !DESKTOP_CLASSES.contains(&class_name(*w).as_str())
            && !title(*w).is_empty()
    })
}

fn active_window() -> Result<HWND> {
    if let Some(front) = foreground()
        && !is_own(front)
        && (shown(front) || DESKTOP_CLASSES.contains(&class_name(front).as_str()))
    {
        return Ok(front);
    }
    let window = normal_windows().find(|w| shown(*w)).context("no app window is open")?;
    let latest = unsafe { GetLastActivePopup(window) };
    Ok(if !latest.is_invalid() && shown(latest) { latest } else { window })
}

fn other_windows(active: HWND) -> Vec<String> {
    normal_windows().filter(|w| *w != active && !fenced(*w)).map(title).take(MAX_WINDOWS).collect()
}

fn roots_of(target: HWND) -> Vec<HWND> {
    let (owner, process) = (root_owner(target), window_process(target));
    let mut above = true;
    let mut roots = vec![target];
    for window in top_level_windows() {
        if window == target {
            above = false;
            continue;
        }
        if roots.len() == MAX_ROOTS {
            break;
        }
        if !shown(window) || is_own(window) {
            continue;
        }
        let class = class_name(window);
        if IGNORED_CLASSES.contains(&class.as_str()) || DESKTOP_CLASSES.contains(&class.as_str()) {
            continue;
        }
        let enabled = unsafe { IsWindowEnabled(window) }.as_bool();
        if root_owner(window) == owner && enabled || above && window_process(window) == process && is_popup(window) {
            roots.push(window);
        }
    }
    roots
}

fn integrity(process: HANDLE) -> Option<u32> {
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let token = OwnedHandle(token);
        let mut buffer = [0u64; 16];
        let mut length = 0;
        GetTokenInformation(token.0, TokenIntegrityLevel, Some(buffer.as_mut_ptr().cast()), size_of_val(&buffer) as u32, &mut length)
            .ok()?;
        let label = &*buffer.as_ptr().cast::<TOKEN_MANDATORY_LABEL>();
        let last = u32::from(*GetSidSubAuthorityCount(label.Label.Sid)).checked_sub(1)?;
        Some(*GetSidSubAuthority(label.Label.Sid, last))
    }
}

fn protection(window: HWND) -> Option<String> {
    if is_own(window) {
        return Some("that is my own window".into());
    }
    let process = window_process(window);
    let image = process_image(process).unwrap_or_default();
    if PROTECTED.iter().any(|p| p.eq_ignore_ascii_case(&image)) || PROTECTED_CLASSES.contains(&class_name(window).as_str()) {
        return Some("this is a Windows security prompt; please answer it yourself".into());
    }
    if guard::current().window(&image, &title(window)) {
        return Some("the user's guardrails keep me out of this app; do not look for another way in".into());
    }
    let level = open_process(process).and_then(|p| integrity(p.0));
    level.is_none_or(|l| l >= HIGH_INTEGRITY).then(|| format!("\"{}\" runs as administrator, so I may not control it", title(window)))
}

fn fenced(window: HWND) -> bool {
    guard::current().window(&process_image(window_process(window)).unwrap_or_default(), &title(window))
}

fn allow(window: HWND) -> Result<()> {
    if !unsafe { IsWindow(Some(window)) }.as_bool() {
        bail!("that window has closed");
    }
    protection(window).map_or(Ok(()), |reason| Err(anyhow!(reason)))
}

struct Aside(Vec<HWND>);

impl Aside {
    const FLAGS: SET_WINDOW_POS_FLAGS =
        SET_WINDOW_POS_FLAGS(SWP_NOMOVE.0 | SWP_NOSIZE.0 | SWP_NOZORDER.0 | SWP_NOACTIVATE.0 | SWP_ASYNCWINDOWPOS.0);

    fn clear(point: POINT) -> Self {
        let mut hidden = Vec::new();
        while let Some(window) = window_at(point).filter(|w| is_own(*w) && !hidden.contains(w) && hidden.len() < 4) {
            let _ = unsafe { SetWindowPos(window, None, 0, 0, 0, 0, Self::FLAGS | SWP_HIDEWINDOW) };
            hidden.push(window);
            let end = Instant::now() + Duration::from_millis(250);
            while window_at(point) == Some(window) && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        Self(hidden)
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        for window in &self.0 {
            let _ = unsafe { SetWindowPos(*window, None, 0, 0, 0, 0, Self::FLAGS | SWP_SHOWWINDOW) };
        }
    }
}

fn send(events: &[INPUT]) -> Result<()> {
    let sent = unsafe { SendInput(events, size_of::<INPUT>() as i32) } as usize;
    if sent != events.len() {
        bail!("Windows blocked the input");
    }
    Ok(())
}

fn mouse_event(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: u32) -> INPUT {
    INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data, dwFlags: flags, ..Default::default() } } }
}

fn keyboard_event(input: KEYBDINPUT) -> INPUT {
    INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: input } }
}

fn unicode_event(unit: u16, up: bool) -> INPUT {
    let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    keyboard_event(KEYBDINPUT { wScan: unit, dwFlags: flags, ..Default::default() })
}

fn key_event(key: VIRTUAL_KEY, up: bool) -> INPUT {
    let extended = [
        VK_UP,
        VK_DOWN,
        VK_LEFT,
        VK_RIGHT,
        VK_HOME,
        VK_END,
        VK_PRIOR,
        VK_NEXT,
        VK_INSERT,
        VK_DELETE,
        VK_LWIN,
        VK_RWIN,
        VK_APPS,
        VK_SNAPSHOT,
    ];
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    if extended.contains(&key) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    let scan = unsafe { MapVirtualKeyW(u32::from(key.0), MAPVK_VK_TO_VSC) } as u16;
    keyboard_event(KEYBDINPUT { wVk: key, wScan: scan, dwFlags: flags, ..Default::default() })
}

fn absolute(value: i32, start: i32, size: i32) -> i32 {
    ((i64::from(value - start) * 65536 + 32768) / i64::from(size.max(1))) as i32
}

fn move_mouse(point: POINT) -> Result<()> {
    let desktop = desktop_area();
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    send(&[mouse_event(flags, absolute(point.x, desktop.x, desktop.width), absolute(point.y, desktop.y, desktop.height), 0)])?;
    for attempt in 0..10 {
        if pointer().is_some_and(|now| (now.x - point.x).abs() <= 1 && (now.y - point.y).abs() <= 1) {
            return Ok(());
        }
        if attempt == 5 {
            let _ = unsafe { SetCursorPos(point.x, point.y) };
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    bail!("the mouse pointer could not be moved there")
}

#[derive(Default)]
struct Held {
    ups: Vec<INPUT>,
}

impl Held {
    fn button(&mut self, button: Button) -> Result<()> {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (down, up) = if (button == Button::Left) != swapped {
            (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP)
        } else {
            (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP)
        };
        self.ups.push(mouse_event(up, 0, 0, 0));
        send(&[mouse_event(down, 0, 0, 0)])
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Result<()> {
        self.ups.push(key_event(key, true));
        send(&[key_event(key, false)])
    }

    fn release(&mut self) -> Result<()> {
        let mut result = Ok(());
        while let Some(up) = self.ups.pop() {
            result = result.and(send(&[up]));
        }
        result
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let _ = self.release();
    }
}

fn tap(modifiers: &[VIRTUAL_KEY], key: VIRTUAL_KEY) -> Result<()> {
    let mut held = Held::default();
    for modifier in modifiers {
        held.key(*modifier)?;
    }
    if !modifiers.contains(&key) {
        held.key(key)?;
    }
    std::thread::sleep(Duration::from_millis(12));
    held.release()?;
    std::thread::sleep(Duration::from_millis(8));
    Ok(())
}

#[derive(Default)]
pub(crate) struct Press(HashMap<Finger, INPUT>);

impl Press {
    pub(crate) fn down(&mut self, finger: Finger) -> Result<()> {
        let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
        let (down, up) = match finger {
            Finger::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
            side if (side == Finger::Left) != swapped => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            _ => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        };
        if self.0.insert(finger, mouse_event(up, 0, 0, 0)).is_some() {
            return Ok(());
        }
        send(&[mouse_event(down, 0, 0, 0)])
    }

    pub(crate) fn up(&mut self, finger: Finger) -> Result<()> {
        self.0.remove(&finger).map_or(Ok(()), |up| send(&[up]))
    }
}

impl Drop for Press {
    fn drop(&mut self) {
        for up in self.0.values() {
            let _ = send(&[*up]);
        }
    }
}

pub(crate) fn glide(x: i32, y: i32) -> Result<()> {
    let desktop = desktop_area();
    let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
    send(&[mouse_event(flags, absolute(x, desktop.x, desktop.width), absolute(y, desktop.y, desktop.height), 0)])
}

pub(crate) fn wheel(x: i16, y: i16) -> Result<()> {
    for (amount, flags) in [(y, MOUSEEVENTF_WHEEL), (x, MOUSEEVENTF_HWHEEL)] {
        if amount != 0 {
            send(&[mouse_event(flags, 0, 0, i32::from(amount) as u32)])?;
        }
    }
    Ok(())
}

pub(crate) fn write_text(text: &str) -> Result<()> {
    for line in text.split_inclusive('\n') {
        let words: Vec<u16> = line.trim_end_matches(['\r', '\n']).encode_utf16().collect();
        for part in words.chunks(TYPED_AT_ONCE) {
            let events: Vec<INPUT> = part.iter().flat_map(|unit| [unicode_event(*unit, false), unicode_event(*unit, true)]).collect();
            send(&events)?;
        }
        if line.ends_with('\n') {
            tap(&[], VK_RETURN)?;
        }
    }
    Ok(())
}

pub(crate) fn press_keys(keys: &str) -> Result<()> {
    let combo = Combo::parse(keys)?;
    tap(&combo.modifiers, combo.key)
}

#[derive(Debug, PartialEq)]
struct Combo {
    modifiers: Vec<VIRTUAL_KEY>,
    key: VIRTUAL_KEY,
}

impl Combo {
    fn parse(text: &str) -> Result<Self> {
        let unknown = || anyhow!("I do not know the key \"{text}\"");
        let lower = text.trim().to_lowercase();
        let (front, last) = match lower.strip_suffix('+') {
            Some("") => ("", "+"),
            Some(rest) => (rest.strip_suffix('+').ok_or_else(unknown)?, "+"),
            None => lower.rsplit_once('+').unwrap_or(("", &lower)),
        };
        let mut modifiers = Vec::new();
        for name in front.split('+').map(str::trim).filter(|n| !n.is_empty()) {
            let key = modifier(name).ok_or_else(unknown)?;
            if !modifiers.contains(&key) {
                modifiers.push(key);
            }
        }
        let last = last.trim();
        if let Some(key) = modifier(last).or_else(|| named_key(last)) {
            return Ok(Self { modifiers, key });
        }
        let mut letters = last.chars();
        let (Some(c), None) = (letters.next(), letters.next()) else { return Err(unknown()) };
        if c.is_ascii_alphanumeric() {
            return Ok(Self { modifiers, key: VIRTUAL_KEY(c.to_ascii_uppercase() as u16) });
        }
        let mapped = unsafe { VkKeyScanW(u16::try_from(u32::from(c)).map_err(|_| unknown())?) };
        let (code, state) = ((mapped & 0xFF) as u16, mapped >> 8);
        if mapped == -1 || state & !1 != 0 {
            return Err(unknown());
        }
        if state & 1 != 0 && !modifiers.contains(&VK_SHIFT) {
            modifiers.push(VK_SHIFT);
        }
        Ok(Self { modifiers, key: VIRTUAL_KEY(code) })
    }

    fn has(&self, key: VIRTUAL_KEY) -> bool {
        self.modifiers.contains(&key)
    }

    fn allowed(&self) -> Result<()> {
        if self.has(VK_CONTROL) && self.has(VK_MENU) && [VK_DELETE, VK_END].contains(&self.key) {
            bail!("Windows keeps Ctrl+Alt+Delete for you");
        }
        if self.has(VK_LWIN) && [VK_L, VK_R, VK_X].contains(&self.key) {
            bail!("I do not lock the PC or open the Run and admin menus from the keyboard");
        }
        Ok(())
    }

    fn closes_window(&self) -> bool {
        self.has(VK_MENU) && self.key == VK_F4
    }

    fn enters_text(&self) -> bool {
        let shortcut = self.has(VK_CONTROL) || self.has(VK_MENU) || self.has(VK_LWIN);
        let pastes = self.has(VK_CONTROL) && self.key == VK_V || self.has(VK_SHIFT) && self.key == VK_INSERT;
        let prints = self.key == VK_SPACE || (0x30..=0x5A).contains(&self.key.0) || (0xBA..=0xE2).contains(&self.key.0);
        pastes || !shortcut && prints
    }
}

fn modifier(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "ctrl" | "control" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" | "windows" | "super" | "meta" | "cmd" => VK_LWIN,
        _ => return None,
    })
}

fn named_key(name: &str) -> Option<VIRTUAL_KEY> {
    Some(match name {
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" | "spacebar" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" | "ins" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" | "page up" | "pgup" => VK_PRIOR,
        "pagedown" | "page down" | "pgdn" | "pgdown" => VK_NEXT,
        "up" | "arrowup" => VK_UP,
        "down" | "arrowdown" => VK_DOWN,
        "left" | "arrowleft" => VK_LEFT,
        "right" | "arrowright" => VK_RIGHT,
        "menu" | "apps" | "contextmenu" => VK_APPS,
        "printscreen" | "prtsc" => VK_SNAPSHOT,
        "plus" => VK_OEM_PLUS,
        "minus" => VK_OEM_MINUS,
        _ => {
            let number: u16 = name.strip_prefix('f')?.parse().ok()?;
            return (1..=24).contains(&number).then(|| VIRTUAL_KEY(VK_F1.0 + number - 1));
        }
    })
}

fn busy_cursor() -> bool {
    unsafe {
        let mut info = CURSORINFO { cbSize: size_of::<CURSORINFO>() as u32, ..Default::default() };
        let busy = [IDC_WAIT, IDC_APPSTARTING].map(|name| LoadCursorW(None, name).unwrap_or_default());
        GetCursorInfo(&mut info).is_ok() && !info.hCursor.is_invalid() && busy.contains(&info.hCursor)
    }
}

struct Glance(Vec<u8>);

impl Glance {
    fn take(area: Area) -> Option<Self> {
        let screen = ScreenDc::open().ok()?;
        let (width, height) = GLANCE;
        let canvas = Canvas::new(&screen, width, height).ok()?;
        unsafe {
            SetStretchBltMode(canvas.dc, COLORONCOLOR);
            let source = Some(screen.0);
            let drawn = StretchBlt(canvas.dc, 0, 0, width, height, source, area.x, area.y, area.width, area.height, SRCCOPY).as_bool();
            let _ = GdiFlush();
            drawn.then(|| Self(canvas.bytes().to_vec()))
        }
    }

    fn differs(&self, other: &Self) -> bool {
        let pairs = self.0.as_chunks::<4>().0.iter().zip(other.0.as_chunks::<4>().0);
        pairs.filter(|(a, b)| a.iter().zip(*b).take(3).any(|(x, y)| x.abs_diff(*y) > 12)).count() > CHANGED_TILES
    }
}

fn picture_of(area: Area) -> Result<Picture> {
    let canvas = Canvas::of_screen(area.x, area.y, area.width, area.height)?;
    let jpeg = encode_jpeg(canvas.bytes(), canvas.width as u32, canvas.height as u32).context("the picture could not be made")?;
    Ok(Picture { jpeg, area })
}

fn encode_jpeg(pixels: &[u8], width: u32, height: u32) -> Result<Vec<u8>> {
    let longest = width.max(height).max(1);
    let fit = |side: u32| if longest <= PICTURE_SIDE { side } else { (side * PICTURE_SIDE / longest).max(1) };
    jpeg(pixels, width * 4, (width, height), (fit(width), fit(height)), PICTURE_QUALITY)
}

pub(crate) fn encode_piece(pixels: &[u8], width: usize, piece: Piece, quality: u8) -> Result<Vec<u8>> {
    let size = (piece.width as u32, piece.height as u32);
    jpeg(&pixels[(piece.y * width + piece.x) * 4..], width as u32 * 4, size, size, f32::from(quality) / 100.0)
}

fn jpeg(pixels: &[u8], stride: u32, (width, height): (u32, u32), fit: (u32, u32), quality: f32) -> Result<Vec<u8>> {
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let bitmap = factory.CreateBitmapFromMemory(width, height, &GUID_WICPixelFormat32bppBGR, stride, pixels)?;
        let source: IWICBitmapSource = if fit == (width, height) {
            bitmap.cast()?
        } else {
            let scaler = factory.CreateBitmapScaler()?;
            scaler.Initialize(&bitmap, fit.0, fit.1, WICBitmapInterpolationModeFant)?;
            scaler.cast()?
        };
        let source = WICConvertBitmapSource(&GUID_WICPixelFormat24bppBGR, &source)?;
        let stream = SHCreateMemStream(None).context("not enough memory")?;
        let encoder = factory.CreateEncoder(&GUID_ContainerFormatJpeg, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        let mut options: Option<IPropertyBag2> = None;
        encoder.CreateNewFrame(&mut frame, &mut options)?;
        let frame = frame.context("no picture frame")?;
        if let Some(options) = &options {
            let mut name = HSTRING::from("ImageQuality").to_vec();
            name.push(0);
            let setting = PROPBAG2 { pstrName: PWSTR(name.as_mut_ptr()), ..Default::default() };
            options.Write(1, &setting, &VARIANT::from(quality))?;
        }
        frame.Initialize(options.as_ref())?;
        frame.SetSize(fit.0, fit.1)?;
        let mut format = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut format)?;
        frame.WriteSource(&source, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        let mut details = STATSTG::default();
        stream.Stat(&mut details, STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut jpeg = vec![0u8; usize::try_from(details.cbSize)?];
        let mut read = 0;
        stream.Read(jpeg.as_mut_ptr().cast(), jpeg.len() as u32, Some(&mut read)).ok()?;
        jpeg.truncate(read as usize);
        Ok(jpeg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Child, Command};
    use windows::Win32::System::Threading::GetCurrentProcess;
    use windows::core::{PCWSTR, w};

    const HELPER: &str = "SCREEN_TEST_WINDOW";
    const TITLE: &str = "Screen control test window";
    const OTHER_TITLE: &str = "Another test window";

    fn at(x: i32, y: i32) -> POINT {
        POINT { x, y }
    }

    fn hook() -> HookState {
        let mut watch = Watch::new();
        watch.started = Instant::now() - Duration::from_secs(10);
        HookState::new(Arc::new(watch))
    }

    fn rest(hook: &HookState) {
        hook.last_event.set(hook.last_event.get() - MOUSE_REST_MS - 100);
        hook.watch.moved_at.store(1, Ordering::Relaxed);
    }

    #[test]
    fn moving_the_mouse_pauses_and_resting_outside_interrupts() {
        let h = hook();
        h.mouse(WM_MOUSEMOVE, at(100, 100), false, |_| false);
        h.mouse(WM_MOUSEMOVE, at(104, 101), false, |_| false);
        assert!(!h.watch.mouse_moving());
        h.mouse(WM_MOUSEMOVE, at(180, 100), false, |_| false);
        assert!(h.watch.mouse_moving());
        h.tick(|| false);
        assert_eq!(h.watch.interrupt(), None);
        rest(&h);
        h.tick(|| false);
        assert_eq!(h.watch.interrupt(), Some(Interrupt::Mouse));
        assert!(!h.watch.mouse_moving());
        h.watch.interrupted_at.store(h.watch.now() - INTERRUPT_SHOWN_MS, Ordering::Relaxed);
        assert_eq!(h.watch.interrupt(), None);
    }

    #[test]
    fn resting_or_clicking_on_the_panel_does_not_interrupt() {
        let h = hook();
        h.mouse(WM_MOUSEMOVE, at(100, 100), false, |_| true);
        h.mouse(WM_MOUSEMOVE, at(300, 100), false, |_| true);
        rest(&h);
        h.tick(|| true);
        h.mouse(WM_LBUTTONDOWN, at(300, 100), false, |_| true);
        assert_eq!(h.watch.interrupt(), None);
        h.mouse(WM_LBUTTONDOWN, at(300, 100), false, |_| false);
        assert_eq!(h.watch.interrupt(), Some(Interrupt::Mouse));
    }

    #[test]
    fn my_own_input_and_small_jitter_never_interrupt() {
        let h = hook();
        h.mouse(WM_MOUSEMOVE, at(0, 0), true, |_| false);
        h.mouse(WM_MOUSEMOVE, at(900, 900), true, |_| false);
        h.mouse(WM_LBUTTONDOWN, at(900, 900), true, |_| false);
        h.key(WM_KEYDOWN, VK_ESCAPE, true, || false);
        h.key(WM_KEYDOWN, VK_A, true, || false);
        for i in 0..40 {
            h.mouse(WM_MOUSEMOVE, at(900 + i % 5, 900), false, |_| false);
        }
        rest(&h);
        h.tick(|| false);
        assert_eq!(h.watch.interrupt(), None);
        assert!(!h.watch.mouse_moving());
    }

    #[test]
    fn keys_are_told_apart() {
        let h = hook();
        h.key(WM_KEYDOWN, VK_LCONTROL, false, || false);
        h.key(WM_KEYDOWN, VK_VOLUME_UP, false, || false);
        assert_eq!(h.watch.interrupt(), None);
        h.key(WM_KEYDOWN, VK_A, false, || true);
        assert!(h.watch.typing_in_panel());
        assert_eq!(h.watch.interrupt(), None);
        h.key(WM_KEYDOWN, VK_A, false, || false);
        assert_eq!(h.watch.interrupt(), Some(Interrupt::Mouse));
        h.key(WM_KEYDOWN, VK_ESCAPE, false, || true);
        h.watch.interrupted_at.store(0, Ordering::Relaxed);
        assert_eq!(h.watch.interrupt(), Some(Interrupt::Escape));
    }

    #[test]
    fn key_names_are_understood() {
        let combo = |modifiers: &[VIRTUAL_KEY], key| Combo { modifiers: modifiers.to_vec(), key };
        assert_eq!(Combo::parse("Ctrl+Shift+T").unwrap(), combo(&[VK_CONTROL, VK_SHIFT], VK_T));
        assert_eq!(Combo::parse("enter").unwrap(), combo(&[], VK_RETURN));
        assert_eq!(Combo::parse("alt+tab").unwrap(), combo(&[VK_MENU], VK_TAB));
        assert_eq!(Combo::parse("win").unwrap(), combo(&[], VK_LWIN));
        assert_eq!(Combo::parse("f12").unwrap(), combo(&[], VK_F12));
        assert_eq!(Combo::parse("ctrl++").unwrap().key, Combo::parse("+").unwrap().key);
        for bad in ["", "hello", "ctrl+", "foo+a", "f99", "a+b"] {
            assert!(Combo::parse(bad).is_err(), "{bad}");
        }
        for refused in ["ctrl+alt+del", "alt+control+delete", "win+l", "Win+R", "win+x"] {
            assert!(Combo::parse(refused).unwrap().allowed().is_err(), "{refused}");
        }
        for (keys, text) in
            [("a", true), ("shift+a", true), ("ctrl+v", true), ("ctrl+a", false), ("enter", false), ("tab", false), (".", true)]
        {
            assert_eq!(Combo::parse(keys).unwrap().enters_text(), text, "{keys}");
        }
    }

    #[test]
    fn names_are_tidied_and_areas_clipped() {
        assert_eq!(tidy("  Save \n\t as\u{200B} \u{E001}", 50), "Save as");
        assert_eq!(tidy("नमस्ते दुनिया", 6), "नमस्ते…");
        let frame = Area { x: -100, y: 0, width: 200, height: 100 };
        assert_eq!(overlap(Area { x: -150, y: 50, width: 100, height: 100 }, frame), Some(Area { x: -100, y: 50, width: 50, height: 50 }));
        assert_eq!(overlap(Area { x: 500, y: 0, width: 5, height: 5 }, frame), None);
    }

    #[test]
    fn mouse_coordinates_survive_scaling() {
        for (start, size) in [(0, 1920), (-1920, 4480), (0, 1366)] {
            for value in [start, start + 1, start + size / 3, start + size - 1] {
                let sent = i64::from(absolute(value, start, size));
                assert_eq!((sent * i64::from(size) / 65536) as i32 + start, value);
            }
        }
    }

    #[test]
    fn this_process_has_a_readable_integrity_level() {
        assert!(integrity(unsafe { GetCurrentProcess() }).unwrap() >= 0x1000);
    }

    #[test]
    fn pictures_are_small_jpegs() {
        let _com = SharedCom::enter().unwrap();
        let pixels: Vec<u8> = (0..2560 * 1440).flat_map(|i: u32| [i as u8, (i >> 8) as u8, (i >> 12) as u8, 0]).collect();
        let jpeg = encode_jpeg(&pixels, 2560, 1440).unwrap();
        assert_eq!(jpeg[..3], [0xFF, 0xD8, 0xFF]);
        let header = jpeg.windows(2).position(|w| w == [0xFF, 0xC0]).unwrap();
        let side = |i: usize| u16::from_be_bytes([jpeg[header + i], jpeg[header + i + 1]]);
        assert_eq!((side(7), side(5)), (1280, 720));
    }

    unsafe extern "system" fn helper_events(window: HWND, message: u32, wide: WPARAM, long: LPARAM) -> LRESULT {
        thread_local! { static DOWN: Cell<i32> = const { Cell::new(0) }; }
        unsafe {
            let say = |text: &str| {
                let _ = SetDlgItemTextW(window, 100, &HSTRING::from(text));
            };
            match message {
                WM_COMMAND => match (wide.0 & 0xFFFF) as i32 {
                    101 => say("pressed"),
                    102 => {
                        let _ = GetDlgItem(Some(window), 101).and_then(|b| DestroyWindow(b));
                    }
                    103 => {
                        say("asking");
                        MessageBoxW(Some(window), w!("Really?"), w!("Question"), MB_YESNO);
                        say("answered");
                    }
                    104 => std::thread::sleep(Duration::from_secs(4)),
                    200 => say("menu chosen"),
                    _ => {}
                },
                WM_RBUTTONUP => {
                    let Ok(menu) = CreatePopupMenu() else { return LRESULT(0) };
                    let _ = AppendMenuW(menu, MF_STRING, 200, w!("Menu choice"));
                    let mut place = POINT::default();
                    let _ = GetCursorPos(&mut place);
                    let _ = TrackPopupMenu(menu, TPM_LEFTALIGN, place.x, place.y, None, window, None);
                }
                WM_LBUTTONDOWN => DOWN.set((long.0 & 0xFFFF) as i32),
                WM_LBUTTONUP => say(&format!("dragged {}", (long.0 & 0xFFFF) as i32 - DOWN.get())),
                WM_DESTROY | WM_TIMER => PostQuitMessage(0),
                _ => return DefWindowProcW(window, message, wide, long),
            }
        }
        LRESULT(0)
    }

    #[test]
    #[ignore = "is the window that the live test starts"]
    fn helper_window() {
        if std::env::var_os(HELPER).is_none() {
            return;
        }
        let _dpi = DpiScope::physical_pixels();
        unsafe {
            let class = WNDCLASSW {
                lpfnWndProc: Some(helper_events),
                lpszClassName: w!("ScreenTest"),
                hCursor: LoadCursorW(None, IDC_ARROW).unwrap(),
                hbrBackground: windows::Win32::Graphics::Gdi::HBRUSH(6 as _),
                ..Default::default()
            };
            RegisterClassW(&class);
            let title = HSTRING::from(std::env::var(HELPER).unwrap_or_default());
            let window = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_APPWINDOW,
                w!("ScreenTest"),
                &title,
                WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                200,
                200,
                700,
                560,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let add = |class: PCWSTR, text: PCWSTR, style: i32, x: i32, y: i32, width: i32, height: i32, id: isize| {
                let tab_stop = if [100, 105, 107].contains(&id) { WINDOW_STYLE(0) } else { WS_TABSTOP };
                let style = WS_CHILD | WS_VISIBLE | tab_stop | WINDOW_STYLE(style as u32);
                let menu = Some(HMENU(id as _));
                CreateWindowExW(WS_EX_CLIENTEDGE, class, text, style, x, y, width, height, Some(window), menu, None, None).unwrap()
            };
            add(w!("STATIC"), w!("ready"), 0, 10, 10, 300, 26, 100);
            add(w!("BUTTON"), w!("Press me"), 0, 10, 45, 120, 30, 101);
            add(w!("BUTTON"), w!("Remove it"), 0, 140, 45, 120, 30, 102);
            add(w!("BUTTON"), w!("Ask"), 0, 270, 45, 120, 30, 103);
            add(w!("BUTTON"), w!("Hang"), 0, 400, 45, 120, 30, 104);
            add(w!("STATIC"), w!("Name"), 0, 10, 85, 80, 26, 105);
            add(w!("EDIT"), w!("old text"), ES_AUTOHSCROLL, 100, 85, 300, 28, 106);
            add(w!("STATIC"), w!("Secret"), 0, 10, 120, 80, 26, 107);
            add(w!("EDIT"), w!("hunter2"), ES_PASSWORD | ES_AUTOHSCROLL, 100, 120, 300, 28, 108);
            add(w!("BUTTON"), w!("Agree"), BS_AUTOCHECKBOX, 10, 155, 120, 28, 109);
            let list = add(w!("LISTBOX"), w!(""), WS_VSCROLL.0 as i32 | LBS_NOTIFY, 10, 190, 200, 140, 110);
            for i in 0..60 {
                let row = HSTRING::from(format!("Row {i}"));
                SendMessageW(list, LB_ADDSTRING, None, Some(LPARAM(row.as_ptr() as isize)));
            }
            add(w!("EDIT"), w!(""), ES_MULTILINE | ES_WANTRETURN, 230, 190, 300, 140, 111);
            SetTimer(Some(window), 1, 60_000, None);
            let mut message = MSG::default();
            while GetMessageW(&mut message, None, 0, 0).as_bool() {
                if !IsDialogMessageW(window, &message).as_bool() {
                    let _ = TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
    }

    struct Helper(Child);

    impl Drop for Helper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn named<'a>(view: &'a View, name: &str) -> &'a Element {
        view.elements.iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name} is missing"))
    }

    fn click(desk: &Desktop, id: u32) -> Result<()> {
        desk.act(&Action::Click { target: Target::Element(id), button: Button::Left, count: 1 })
    }

    fn timed<T>(label: &str, work: impl FnOnce() -> T) -> T {
        let started = Instant::now();
        let result = work();
        println!("{label}: {:?}", started.elapsed());
        result
    }

    fn state(desk: &Desktop) -> String {
        desk.settle(Duration::from_millis(700));
        let view = desk.look(false).unwrap();
        view.elements.iter().find(|e| e.role == "text").map(|e| e.name.clone()).unwrap_or_default()
    }

    #[test]
    #[ignore = "opens its own window and moves the mouse for a few seconds"]
    fn drives_its_own_window() {
        let program = std::env::current_exe().unwrap();
        let module = module_path!().split_once("::").unwrap().1;
        let arguments = [format!("{module}::helper_window"), "--exact".into(), "--ignored".into(), "--nocapture".into()];
        let open = |title: &str| {
            let mut command = Command::new(&program);
            let helper = Helper(command.args(&arguments).env(HELPER, title).stdout(std::process::Stdio::null()).spawn().unwrap());
            std::thread::sleep(Duration::from_millis(1200));
            helper
        };
        let _helper = open(TITLE);
        let other = open(OTHER_TITLE);
        let desk = timed("start", Desktop::start).unwrap();
        desk.act(&Action::Focus(TITLE.into())).unwrap();
        desk.act(&Action::Focus(OTHER_TITLE.into())).unwrap();
        let second = desk.look(false).unwrap();
        assert_eq!(second.title, OTHER_TITLE);
        assert!(second.windows.contains(&TITLE.to_owned()));
        let minimised = unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }.unwrap();
        let _ = unsafe { ShowWindowAsync(minimised, SW_MINIMIZE) };
        std::thread::sleep(Duration::from_millis(400));
        timed("bring back a minimised window", || desk.act(&Action::Focus(TITLE.into()))).unwrap();
        assert_eq!(desk.look(false).unwrap().title, TITLE);
        timed("switch window", || desk.act(&Action::Focus(OTHER_TITLE.into()))).unwrap();
        let second = desk.look(false).unwrap();
        click(&desk, named(&second, "Row 3").id).unwrap();
        drop(other);
        timed("focus", || desk.act(&Action::Focus(TITLE.into()))).unwrap();
        let first = timed("first look", || desk.look(false)).unwrap();
        assert_eq!(first.title, TITLE);
        assert!(!first.windows.contains(&TITLE.to_owned()));
        let view = timed("second look", || desk.look(false)).unwrap();
        let ids = |v: &View| v.elements.iter().map(|e| (e.id, e.name.clone())).collect::<Vec<_>>();
        assert_eq!(ids(&first), ids(&view));
        println!("elements {}", view.elements.len());
        let secret = view.elements.iter().find(|e| e.secret).unwrap();
        assert!(secret.value.is_none());
        assert!(!format!("{view:?}").contains("hunter2"));
        assert!(view.elements.iter().any(|e| e.name == "Row 0") && !view.elements.iter().any(|e| e.name == "Row 50"));

        timed("click button", || click(&desk, named(&view, "Press me").id)).unwrap();
        timed("settle", || desk.settle(Duration::from_millis(1500)));
        assert_eq!(state(&desk), "pressed");
        click(&desk, named(&view, "Agree").id).unwrap();
        assert!(named(&desk.look(false).unwrap(), "Agree").selected);

        let field = view.elements.iter().find(|e| e.value.as_deref() == Some("old text")).unwrap().id;
        let write = |text: &str, target, replace| desk.act(&Action::Type { text: text.into(), target, replace });
        timed("type 16 letters", || write("नमस्ते, Sir 😀 42", Some(Target::Element(field)), true)).unwrap();
        let value = |id: u32| desk.look(false).unwrap().elements.into_iter().find(|e| e.id == id).unwrap().value;
        assert_eq!(value(field).as_deref(), Some("नमस्ते, Sir 😀 42"));
        desk.act(&Action::Keys("end".into())).unwrap();
        write("!", None, false).unwrap();
        assert_eq!(value(field).as_deref(), Some("नमस्ते, Sir 😀 42!"));
        assert!(write("x", Some(Target::Element(secret.id)), false).unwrap_err().to_string().contains("password"));
        let refused = write("a\tb", Some(Target::Element(field)), true).unwrap_err().to_string();
        assert!(refused.contains("password"), "{refused}");
        assert!(desk.act(&Action::Keys("x".into())).unwrap_err().to_string().contains("password"));
        let notes = view.elements.iter().rfind(|e| ["text field", "document"].contains(&e.role.as_str())).unwrap().id;
        timed("type 1000 letters", || write(&"word ".repeat(200), Some(Target::Element(notes)), false)).unwrap();
        write("one\ntwo", Some(Target::Element(notes)), true).unwrap();
        assert_eq!(value(notes).as_deref(), Some("one two"));

        let row = named(&view, "Row 2");
        timed("click row", || click(&desk, row.id)).unwrap();
        desk.settle(Duration::from_millis(600));
        assert!(named(&desk.look(false).unwrap(), "Row 2").selected);
        timed("scroll", || desk.act(&Action::Scroll { target: Some(Target::Element(row.id)), amount: -5 })).unwrap();
        desk.settle(Duration::from_millis(600));
        let scrolled = desk.look(false).unwrap();
        assert!(!scrolled.elements.iter().any(|e| e.name == "Row 0") && scrolled.elements.iter().any(|e| e.name == "Row 16"));

        let shown = timed("look with picture", || desk.look(true)).unwrap();
        let picture = shown.picture.unwrap();
        println!("picture {} KB", picture.jpeg.len() / 1024);
        let window = named(&view, "Press me").area;
        let spot = |dx: i32, dy: i32| Target::Point {
            x: (window.x + dx - picture.area.x) as f32 / picture.area.width as f32,
            y: (window.y + dy - picture.area.y) as f32 / picture.area.height as f32,
        };
        timed("drag", || desk.act(&Action::Drag { from: spot(20, 330), to: spot(220, 340) })).unwrap();
        let dragged = state(&desk);
        let distance: i32 = dragged.strip_prefix("dragged ").unwrap().parse().unwrap();
        assert!((198..=202).contains(&distance), "{distance}");
        desk.act(&Action::Click { target: spot(20, 330), button: Button::Right, count: 1 }).unwrap();
        desk.settle(Duration::from_millis(700));
        let menu = desk.look(false).unwrap();
        click(&desk, named(&menu, "Menu choice").id).unwrap();
        assert_eq!(state(&desk), "menu chosen");

        timed("click that opens a dialog", || click(&desk, named(&view, "Ask").id)).unwrap();
        desk.settle(Duration::from_millis(700));
        let question = desk.look(false).unwrap();
        assert_eq!(question.title, "Question");
        let yes = question.elements.iter().find(|e| e.role == "button" && e.name.to_lowercase().contains('y')).unwrap();
        click(&desk, yes.id).unwrap();
        assert_eq!(state(&desk), "answered");

        let now = desk.look(false).unwrap();
        click(&desk, named(&now, "Remove it").id).unwrap();
        desk.settle(Duration::from_millis(500));
        assert!(click(&desk, named(&now, "Press me").id).is_err());
        assert!(desk.act(&Action::Focus("no such window 7f3a".into())).is_err());
        assert!(desk.act(&Action::Keys("win+r".into())).is_err());

        click(&desk, named(&now, "Hang").id).unwrap();
        let stuck = timed("look at a frozen window", || desk.look(false));
        println!("frozen window: {:?}", stuck.map(|v| (v.elements.len(), v.truncated)).map_err(|e| e.to_string()));
        assert_eq!(desk.interrupted(), None);
        timed("stop", || drop(desk));
    }
}
