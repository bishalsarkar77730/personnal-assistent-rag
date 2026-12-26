use std::collections::HashMap;
use std::ffi::c_void;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_CANCELLED, ERROR_FILE_NOT_FOUND, ERROR_NO_ASSOCIATION, ERROR_NOT_ALL_ASSIGNED,
    ERROR_PATH_NOT_FOUND, FILETIME, GetLastError, HANDLE, HWND, LPARAM, LUID, PROPERTYKEY, RECT, RPC_E_CHANGED_MODE, SetLastError,
    WIN32_ERROR, WPARAM,
};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{
    CLSCTX_ALL, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoSetProxyBlanket, CoTaskMemFree, CoUninitialize, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Power::{
    GetPwrCapabilities, GetSystemPowerStatus, SYSTEM_POWER_CAPABILITIES, SYSTEM_POWER_STATUS, SetSuspendState,
};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_ANY, RegGetValueW};
use windows::Win32::System::Shutdown::{
    EWX_POWEROFF, EWX_REBOOT, ExitWindowsEx, LockWorkStation, SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER, SHTDN_REASON_MINOR_OTHER,
};
use windows::Win32::System::SystemInformation::{GetSystemWindowsDirectoryW, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetSystemTimes, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_GENERIC_FLAG_TYPE,
    WbemLocator,
};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures,
    FOLDERID_Profile, FOLDERID_Videos, IEnumShellItems, IShellDispatch, IShellItem, IShellItem2, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI,
    SEE_MASK_IDLIST, SEE_MASK_NOASYNC, SHCreateItemFromParsingName, SHELLEXECUTEINFOW, SHGetKnownFolderItem, SHGetKnownFolderPath,
    SHParseDisplayName, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING, Shell, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, EnumChildWindows, EnumWindows, GW_OWNER, GetClassNameW, GetSystemMetrics, GetWindow, GetWindowRect,
    GetWindowTextW, GetWindowThreadProcessId, HWND_MESSAGE, IsIconic, IsWindow, IsWindowVisible, PostMessageW, SC_MONITORPOWER,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNORMAL, SendMessageW, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_CLOSE, WM_SYSCOMMAND,
};
use windows::core::{BOOL, BSTR, GUID, HRESULT, HSTRING, PCWSTR, PWSTR, w};

use crate::guard;
use crate::nlu::PowerAction;
use crate::nlu::apps::{App, Launch};

const VOLUME_STEP: i32 = 10;
const BRIGHTNESS_STEP: i32 = 10;
const CLOSE_WAIT: Duration = Duration::from_millis(2500);
const WMI_WAIT_MS: i32 = 4000;
const RPC_C_AUTHN_WINNT: u32 = 10;
const RPC_C_AUTHZ_NONE: u32 = 0;
pub(crate) const FRAME_HOST: &str = "ApplicationFrameHost.exe";
const APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };
const LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
const LINK_ARGUMENTS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };
const WEB_APP_HOSTS: [&str; 6] = ["chrome_proxy.exe", "msedge_proxy.exe", "brave_proxy.exe", "chrome.exe", "msedge.exe", "brave.exe"];
const SHARED_HOSTS: [&str; 16] = [
    "explorer.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "wt.exe",
    "windowsterminal.exe",
    "rundll32.exe",
    "msiexec.exe",
    "mmc.exe",
    "wscript.exe",
    "cscript.exe",
    "java.exe",
    "javaw.exe",
    "python.exe",
    "pythonw.exe",
];
const FOLDER_WINDOW: &str = "CabinetWClass";
const OPEN_AT: &str = "--app-launch-url-for-shortcuts-menu-item=";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Closed {
    Closed,
    NotRunning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaKey {
    PlayPause,
    Next,
    Previous,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub cpu: f32,
    pub ram: f32,
    pub battery: Option<u8>,
    pub charging: bool,
    pub disk_free_gb: f64,
    pub uptime_minutes: u64,
}

pub(crate) struct ComScope(bool);

impl ComScope {
    pub(crate) fn enter() -> Result<Self> {
        let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        if result == RPC_E_CHANGED_MODE {
            return Ok(Self(false));
        }
        result.ok().context("Windows COM could not be started")?;
        Ok(Self(true))
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

pub(crate) struct DpiScope(DPI_AWARENESS_CONTEXT);

impl DpiScope {
    pub(crate) fn physical_pixels() -> Self {
        Self(unsafe { SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) })
    }
}

impl Drop for DpiScope {
    fn drop(&mut self) {
        if !self.0.0.is_null() {
            unsafe { SetThreadDpiAwarenessContext(self.0) };
        }
    }
}

pub(crate) struct OwnedHandle(pub(crate) HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub(crate) struct ItemIdList(*mut ITEMIDLIST);

impl ItemIdList {
    pub(crate) fn parse(name: &HSTRING) -> windows::core::Result<Self> {
        let mut list = std::ptr::null_mut();
        unsafe { SHParseDisplayName(name, None, &mut list, 0, None)? };
        Ok(Self(list))
    }

    pub(crate) fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0
    }
}

impl Drop for ItemIdList {
    fn drop(&mut self) {
        unsafe { CoTaskMemFree(Some(self.0.cast_const().cast())) };
    }
}

fn take_string(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    let owned = unsafe { text.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(text.0.cast_const().cast())) };
    owned
}

pub(crate) fn known_folder(id: &GUID) -> Result<PathBuf> {
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.context("Windows did not return that folder")?;
    take_string(path).map(PathBuf::from).context("Windows returned an unreadable folder path")
}

pub(crate) enum ShellTarget<'a> {
    Name(&'a str),
    Item(&'a ItemIdList),
}

pub(crate) fn shell_open(target: ShellTarget) -> windows::core::Result<()> {
    let home = known_folder(&FOLDERID_Profile).map(|p| HSTRING::from(p.as_path())).unwrap_or_default();
    let file;
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    if !home.is_empty() {
        info.lpDirectory = PCWSTR(home.as_ptr());
    }
    match target {
        ShellTarget::Name(name) => {
            file = HSTRING::from(name);
            info.lpFile = PCWSTR(file.as_ptr());
        }
        ShellTarget::Item(item) => {
            info.fMask |= SEE_MASK_IDLIST;
            info.lpIDList = item.as_ptr().cast_mut().cast();
        }
    }
    unsafe { ShellExecuteExW(&mut info) }
}

fn is_code(error: &windows::core::Error, codes: &[WIN32_ERROR]) -> bool {
    codes.iter().any(|c| error.code() == HRESULT::from_win32(c.0))
}

pub(crate) fn explain_open(name: &str, error: windows::core::Error) -> anyhow::Error {
    if is_code(&error, &[ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND]) {
        anyhow!("{name} is not installed on this PC")
    } else if is_code(&error, &[ERROR_NO_ASSOCIATION]) {
        anyhow!("no app on this PC can open {name}")
    } else if is_code(&error, &[ERROR_CANCELLED]) {
        anyhow!("opening {name} was cancelled")
    } else {
        anyhow!("{name} could not be opened: {}", error.message())
    }
}

fn protocol_registered(scheme: &str) -> bool {
    unsafe { RegGetValueW(HKEY_CLASSES_ROOT, &HSTRING::from(scheme), w!("URL Protocol"), RRF_RT_ANY, None, None, None) }.is_ok()
}

fn home_folder(name: &str) -> Result<PathBuf> {
    let id = match name {
        "Desktop" => &FOLDERID_Desktop,
        "Documents" => &FOLDERID_Documents,
        "Downloads" => &FOLDERID_Downloads,
        "Pictures" => &FOLDERID_Pictures,
        "Videos" => &FOLDERID_Videos,
        "Music" => &FOLDERID_Music,
        _ => bail!("{name} is not a folder I know"),
    };
    known_folder(id)
}

pub fn launch(app: &App) -> Result<()> {
    ensure!(!guard::current().app(app), "{} is on your list of apps I may not touch", app.id);
    let _com = ComScope::enter()?;
    match &app.launch {
        Launch::Url(address) => open_url(address),
        Launch::Shell(target) => {
            if let Some(scheme) = target.strip_suffix(':')
                && !protocol_registered(scheme)
            {
                bail!("{} is not installed on this PC", app.id);
            }
            shell_open(ShellTarget::Name(target)).map_err(|e| explain_open(&app.id, e))
        }
        Launch::HomeFolder(name) => {
            let folder = home_folder(name)?;
            if !folder.is_dir() {
                bail!("the {} folder does not exist", app.id);
            }
            let item = ItemIdList::parse(&HSTRING::from(folder.as_path())).map_err(|e| explain_open(&app.id, e))?;
            shell_open(ShellTarget::Item(&item)).map_err(|e| explain_open(&app.id, e))
        }
        Launch::AppId(id) => {
            if id.trim().is_empty() {
                bail!("{} has no launch entry in Windows", app.id);
            }
            let item = ItemIdList::parse(&HSTRING::from(format!("shell:AppsFolder\\{id}")))
                .map_err(|_| anyhow!("{} is not installed on this PC", app.id))?;
            shell_open(ShellTarget::Item(&item)).map_err(|e| explain_open(&app.id, e))
        }
    }
}

fn is_web_app(target: &Path, arguments: &str) -> bool {
    let host = target.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    WEB_APP_HOSTS.contains(&host.as_str())
        && arguments.split_whitespace().any(|a| a.len() > "--app-id=".len() && a.starts_with("--app-id="))
}

fn shortcut(id: &str) -> Option<(PathBuf, String)> {
    let item: IShellItem2 = unsafe { SHCreateItemFromParsingName(&HSTRING::from(format!("shell:AppsFolder\\{id}")), None) }.ok()?;
    let read = |key: &PROPERTYKEY| unsafe { item.GetString(key) }.ok().and_then(take_string);
    Some((PathBuf::from(read(&LINK_TARGET)?), read(&LINK_ARGUMENTS).unwrap_or_default()))
}

fn web_app(id: &str) -> Option<(PathBuf, String)> {
    shortcut(id).filter(|(target, arguments)| is_web_app(target, arguments) && target.is_file())
}

fn own_image(id: &str, target: Option<&Path>) -> Option<String> {
    let named = |path: &Path| path.file_name().map(|n| n.to_string_lossy().into_owned());
    let image = target.and_then(named).or_else(|| named(Path::new(id)))?;
    let lower = image.to_ascii_lowercase();
    let shared = SHARED_HOSTS.contains(&lower.as_str()) || WEB_APP_HOSTS.contains(&lower.as_str());
    (lower.ends_with(".exe") && !shared).then_some(image)
}

fn squeezed(text: &str) -> String {
    text.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn image_is(image: &str, name: &str) -> bool {
    let stem = squeezed(image.rsplit_once('.').map_or(image, |(stem, _)| stem));
    let name = squeezed(name);
    name.chars().count() >= 3 && (stem == name || stem.strip_prefix(&name).is_some_and(|rest| matches!(rest, "32" | "64" | "x64" | "app")))
}

fn title_is(title: &str, name: &str) -> bool {
    let (title, name) = (title.trim().to_lowercase(), name.trim().to_lowercase());
    name.chars().count() >= 3
        && (title == name || [" - ", " \u{2013} ", " \u{2014} ", " | "].iter().any(|dash| title.ends_with(&format!("{dash}{name}"))))
}

fn window_text(window: HWND, class: bool) -> String {
    let mut buffer = [0u16; 512];
    let length = if class { unsafe { GetClassNameW(window, &mut buffer) } } else { unsafe { GetWindowTextW(window, &mut buffer) } };
    String::from_utf16_lossy(&buffer[..length.max(0) as usize])
}

fn closable(window: HWND) -> bool {
    let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
    !owned
        && unsafe { IsWindowVisible(window) }.as_bool()
        && has_area(window)
        && cloaked(window) == 0
        && window_process(window) != std::process::id()
}

fn folder_windows(name: Option<&str>) -> Vec<HWND> {
    top_level_windows()
        .into_iter()
        .filter(|w| closable(*w) && window_text(*w, true) == FOLDER_WINDOW)
        .filter(|w| name.is_none_or(|name| window_text(*w, false).to_lowercase().contains(&name.to_lowercase())))
        .collect()
}

fn windows_named(name: &str) -> Vec<HWND> {
    top_level_windows()
        .into_iter()
        .filter(|w| closable(*w))
        .filter(|w| {
            let image = process_image(window_process(*w)).unwrap_or_default();
            let shell = image.eq_ignore_ascii_case("explorer.exe");
            !shell && (image_is(&image, name) || title_is(&window_text(*w, false), name))
        })
        .collect()
}

fn windows_with_id(id: &str) -> Vec<HWND> {
    top_level_windows()
        .into_iter()
        .filter(|w| unsafe { IsWindowVisible(*w) }.as_bool() && has_area(*w) && cloaked(*w) == 0)
        .filter(|w| window_app_id(*w).is_some_and(|own| own.eq_ignore_ascii_case(id)))
        .collect()
}

pub fn open_in_app(app: &App, address: &str) -> Result<bool> {
    let Launch::AppId(id) = &app.launch else { return Ok(false) };
    ensure!(!guard::current().app(app), "{} is on your list of apps I may not touch", app.id);
    let url = checked_url(address)?;
    let _com = ComScope::enter()?;
    let Some((target, arguments)) = web_app(id) else { return Ok(false) };
    let before = windows_with_id(id);
    if let Err(error) = Command::new(&target).raw_arg(arguments.trim()).arg(format!("{OPEN_AT}{url}")).spawn() {
        tracing::warn!(%error, "the installed app could not be started with a page");
        return Ok(false);
    }
    for window in before {
        let _ = unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
    }
    Ok(true)
}

pub(crate) fn checked_url(address: &str) -> Result<url::Url> {
    let parsed = url::Url::parse(address.trim()).context("that is not a valid web address")?;
    if !matches!(parsed.scheme(), "http" | "https") {
        bail!("only http and https addresses can be opened");
    }
    Ok(parsed)
}

pub fn open_url(address: &str) -> Result<()> {
    let parsed = checked_url(address)?;
    let _com = ComScope::enter()?;
    shell_open(ShellTarget::Name(parsed.as_str())).map_err(|e| explain_open("the web page", e))
}

unsafe extern "system" fn collect_window(window: HWND, list: LPARAM) -> BOOL {
    let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
    list.push(window);
    true.into()
}

pub(crate) fn top_level_windows() -> Vec<HWND> {
    let mut windows = Vec::with_capacity(256);
    let _ = unsafe { EnumWindows(Some(collect_window), LPARAM(&raw mut windows as isize)) };
    windows
}

pub(crate) fn child_windows(parent: HWND) -> Vec<HWND> {
    let mut windows = Vec::new();
    let _ = unsafe { EnumChildWindows(Some(parent), Some(collect_window), LPARAM(&raw mut windows as isize)) };
    windows
}

pub(crate) fn window_process(window: HWND) -> u32 {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    pid
}

pub(crate) fn open_process(pid: u32) -> Option<OwnedHandle> {
    unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok().map(OwnedHandle)
}

pub(crate) fn process_image(pid: u32) -> Option<String> {
    let process = open_process(pid)?;
    let mut buffer = [0u16; 1024];
    let mut length = buffer.len() as u32;
    unsafe { QueryFullProcessImageNameW(process.0, PROCESS_NAME_WIN32, PWSTR(buffer.as_mut_ptr()), &mut length) }.ok()?;
    let path = String::from_utf16_lossy(&buffer[..length as usize]);
    path.rsplit('\\').next().map(str::to_owned)
}

pub(crate) fn cloaked(window: HWND) -> u32 {
    let mut value = 0u32;
    let read = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, (&raw mut value).cast::<c_void>(), size_of::<u32>() as u32) };
    if read.is_ok() { value } else { 0 }
}

fn process_app_id(pid: u32) -> Option<String> {
    let process = open_process(pid)?;
    let mut buffer = [0u16; 256];
    let mut length = buffer.len() as u32;
    let result = unsafe { GetApplicationUserModelId(process.0, &mut length, Some(PWSTR(buffer.as_mut_ptr()))) };
    (result.is_ok() && length > 1).then(|| String::from_utf16_lossy(&buffer[..length as usize - 1]))
}

fn app_ids_of(image: &str) -> Vec<String> {
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else { return Vec::new() };
    let snapshot = OwnedHandle(snapshot);
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    let mut ids = Vec::new();
    let mut more = unsafe { Process32FirstW(snapshot.0, &mut entry) }.is_ok();
    while more {
        let end = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
        if String::from_utf16_lossy(&entry.szExeFile[..end]).eq_ignore_ascii_case(image) {
            ids.extend(process_app_id(entry.th32ProcessID));
        }
        more = unsafe { Process32NextW(snapshot.0, &mut entry) }.is_ok();
    }
    ids
}

fn window_app_id(window: HWND) -> Option<String> {
    let store: IPropertyStore = unsafe { SHGetPropertyStoreForWindow(window) }.ok()?;
    let value = unsafe { store.GetValue(&APP_USER_MODEL_ID) }.ok()?;
    take_string(unsafe { PropVariantToStringAlloc(&value) }.ok()?)
}

fn has_area(window: HWND) -> bool {
    let mut area = RECT::default();
    unsafe { IsIconic(window) }.as_bool()
        || unsafe { GetWindowRect(window, &mut area) }.is_ok() && area.right > area.left && area.bottom > area.top
}

fn windows_of(image: &str) -> Vec<HWND> {
    let mut images: HashMap<u32, String> = HashMap::new();
    let mut image_of = move |pid: u32| images.entry(pid).or_insert_with(|| process_image(pid).unwrap_or_default()).clone();
    let mut packaged: Option<Vec<String>> = None;
    let mut found = Vec::new();
    for window in top_level_windows() {
        let owned = unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid());
        if owned || !unsafe { IsWindowVisible(window) }.as_bool() || !has_area(window) {
            continue;
        }
        let holder = image_of(window_process(window));
        if holder.eq_ignore_ascii_case(image) {
            if cloaked(window) & 1 == 0 {
                found.push(window);
            }
        } else if holder.eq_ignore_ascii_case(FRAME_HOST) && cloaked(window) == 0 {
            let hosts = child_windows(window).into_iter().any(|c| image_of(window_process(c)).eq_ignore_ascii_case(image));
            let belongs = hosts || {
                let ids = packaged.get_or_insert_with(|| app_ids_of(image));
                !ids.is_empty() && window_app_id(window).is_some_and(|id| ids.iter().any(|i| i.eq_ignore_ascii_case(&id)))
            };
            if belongs {
                found.push(window);
            }
        }
    }
    found
}

pub fn close(app: &App) -> Result<Closed> {
    ensure!(!guard::current().app(app), "{} is on your list of apps I may not touch", app.id);
    let _com = ComScope::enter()?;
    let folders = app.process.is_some_and(|image| image.eq_ignore_ascii_case("explorer.exe"));
    let mut windows = match (app.process, &app.launch) {
        (Some(_), _) if folders => folder_windows(None),
        (Some(image), _) => windows_of(image),
        (None, Launch::HomeFolder(_)) => folder_windows(Some(&app.id)),
        (None, Launch::Url(_)) => bail!("{} opens as a page in the browser; close that tab or the browser", app.id),
        (None, Launch::AppId(id)) if !id.trim().is_empty() => {
            let link = shortcut(id);
            let web = link.as_ref().is_some_and(|(target, arguments)| is_web_app(target, arguments));
            let mut found = windows_with_id(id);
            if found.is_empty()
                && !web
                && let Some(image) = own_image(id, link.as_ref().map(|(target, _)| target.as_path()))
            {
                found = windows_of(&image);
            }
            found
        }
        _ => Vec::new(),
    };
    if windows.is_empty() && !folders && !matches!(app.launch, Launch::HomeFolder(_)) {
        windows = windows_named(&app.id);
    }
    if windows.is_empty() {
        return Ok(Closed::NotRunning);
    }
    let mut asked = Vec::with_capacity(windows.len());
    let mut refused = None;
    for window in windows {
        match unsafe { PostMessageW(Some(window), WM_CLOSE, WPARAM(0), LPARAM(0)) } {
            Ok(()) => asked.push(window),
            Err(error) => refused = Some(error),
        }
    }
    if let Some(error) = refused {
        if is_code(&error, &[ERROR_ACCESS_DENIED]) {
            bail!("{} is running as administrator, so Windows does not let me close it", app.id);
        }
        if asked.is_empty() {
            bail!("{} could not be closed: {}", app.id, error.message());
        }
    }
    let deadline = Instant::now() + CLOSE_WAIT;
    let open = |w: &HWND| unsafe { IsWindow(Some(*w)).as_bool() && IsWindowVisible(*w).as_bool() } && cloaked(*w) == 0;
    while asked.iter().any(open) {
        if Instant::now() >= deadline {
            bail!("I asked {} to close but it is still open; it may be waiting for you to save something", app.id);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(Closed::Closed)
}

fn with_volume<T>(work: impl FnOnce(&IAudioEndpointVolume) -> windows::core::Result<T>) -> Result<T> {
    let _com = ComScope::enter()?;
    let endpoint: IAudioEndpointVolume = unsafe {
        let devices: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).context("Windows audio is not available")?;
        let speaker = devices.GetDefaultAudioEndpoint(eRender, eMultimedia).context("no speaker or headphone is connected")?;
        speaker.Activate(CLSCTX_ALL, None).context("the speaker volume cannot be controlled")?
    };
    work(&endpoint).context("the volume could not be changed")
}

fn read_percent(endpoint: &IAudioEndpointVolume) -> windows::core::Result<u8> {
    let level = unsafe { endpoint.GetMasterVolumeLevelScalar()? };
    Ok((level * 100.0).round().clamp(0.0, 100.0) as u8)
}

fn write_percent(endpoint: &IAudioEndpointVolume, percent: u8) -> windows::core::Result<u8> {
    unsafe {
        endpoint.SetMasterVolumeLevelScalar(f32::from(percent.min(100)) / 100.0, std::ptr::null())?;
        if percent > 0 && endpoint.GetMute()?.as_bool() {
            endpoint.SetMute(false, std::ptr::null())?;
        }
    }
    read_percent(endpoint)
}

fn stepped(current: u8, up: bool, step: i32) -> u8 {
    (i32::from(current) + if up { step } else { -step }).clamp(0, 100) as u8
}

pub fn step_volume(up: bool) -> Result<u8> {
    with_volume(|endpoint| {
        let target = stepped(read_percent(endpoint)?, up, VOLUME_STEP);
        if up {
            return write_percent(endpoint, target);
        }
        unsafe { endpoint.SetMasterVolumeLevelScalar(f32::from(target) / 100.0, std::ptr::null())? };
        read_percent(endpoint)
    })
}

pub fn set_volume(percent: u8) -> Result<u8> {
    with_volume(|endpoint| write_percent(endpoint, percent))
}

pub fn audible_volume() -> Result<u8> {
    with_volume(|endpoint| if unsafe { endpoint.GetMute()? }.as_bool() { Ok(0) } else { read_percent(endpoint) })
}

pub fn toggle_mute() -> Result<bool> {
    with_volume(|endpoint| unsafe {
        let muted = !endpoint.GetMute()?.as_bool();
        endpoint.SetMute(muted, std::ptr::null())?;
        Ok(endpoint.GetMute()?.as_bool())
    })
}

struct Panel {
    services: IWbemServices,
    _com: ComScope,
}

impl Panel {
    fn connect() -> Result<Self> {
        let com = ComScope::enter()?;
        let services = unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &empty, &empty, &empty, 0, &empty, None)?;
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            services
        };
        Ok(Self { services, _com: com })
    }

    fn active(&self, class: &str) -> Result<IWbemClassObject> {
        const UNSUPPORTED: &str = "this screen does not let Windows change its brightness; use the buttons on the monitor";
        let query = BSTR::from(format!("SELECT * FROM {class} WHERE Active = TRUE"));
        let flags = WBEM_GENERIC_FLAG_TYPE(WBEM_FLAG_FORWARD_ONLY.0 | WBEM_FLAG_RETURN_IMMEDIATELY.0);
        let mut row = [None];
        let mut count = 0;
        unsafe {
            let rows = self.services.ExecQuery(&BSTR::from("WQL"), &query, flags, None).context(UNSUPPORTED)?;
            rows.Next(WMI_WAIT_MS, &mut row, &mut count).ok().context(UNSUPPORTED)?;
        }
        let [row] = row;
        row.context(UNSUPPORTED)
    }

    fn property(object: &IWbemClassObject, name: PCWSTR) -> Result<VARIANT> {
        let mut value = VARIANT::default();
        unsafe { object.Get(name, 0, &mut value, None, None)? };
        Ok(value)
    }

    fn level(&self) -> Result<u8> {
        let value = Self::property(&self.active("WmiMonitorBrightness")?, w!("CurrentBrightness"))?;
        let level = u32::try_from(&value).context("the screen reported an unreadable brightness")?;
        Ok(level.min(100) as u8)
    }

    fn set_level(&self, percent: u8) -> Result<u8> {
        let percent = percent.min(100);
        let class = BSTR::from("WmiMonitorBrightnessMethods");
        let method = w!("WmiSetBrightness");
        let monitor = Self::property(&self.active("WmiMonitorBrightnessMethods")?, w!("__PATH"))?;
        let path = BSTR::try_from(&monitor).context("the screen has no WMI path")?;
        unsafe {
            let mut definition = None;
            self.services.GetObject(&class, Default::default(), None, Some(&mut definition), None)?;
            let mut signature = None;
            definition.context("Windows has no brightness control")?.GetMethod(method, 0, &mut signature, std::ptr::null_mut())?;
            let input = signature.context("Windows has no brightness control")?.SpawnInstance(0)?;
            input.Put(w!("Timeout"), 0, &VARIANT::from(1i32), 0)?;
            input.Put(w!("Brightness"), 0, &VARIANT::from(percent), 0)?;
            self.services
                .ExecMethod(&path, &BSTR::from("WmiSetBrightness"), Default::default(), None, &input, None, None)
                .context("the screen refused the new brightness")?;
        }
        Ok(percent)
    }
}

pub fn step_brightness(up: bool) -> Result<u8> {
    let panel = Panel::connect()?;
    panel.set_level(stepped(panel.level()?, up, BRIGHTNESS_STEP))
}

pub fn set_brightness(percent: u8) -> Result<u8> {
    Panel::connect()?.set_level(percent)
}

fn key_event(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: KEYEVENTF_EXTENDEDKEY | flags, ..Default::default() } },
    }
}

pub fn media(key: MediaKey) -> Result<()> {
    let code = match key {
        MediaKey::PlayPause => VK_MEDIA_PLAY_PAUSE,
        MediaKey::Next => VK_MEDIA_NEXT_TRACK,
        MediaKey::Previous => VK_MEDIA_PREV_TRACK,
    };
    let events = [key_event(code, KEYBD_EVENT_FLAGS(0)), key_event(code, KEYEVENTF_KEYUP)];
    let sent = unsafe { SendInput(&events, size_of::<INPUT>() as i32) };
    if sent as usize != events.len() {
        bail!("Windows blocked the media key: {}", windows::core::Error::from_thread().message());
    }
    Ok(())
}

pub(crate) struct ScreenDc(pub(crate) HDC);

impl Drop for ScreenDc {
    fn drop(&mut self) {
        unsafe { ReleaseDC(None, self.0) };
    }
}

pub(crate) struct Canvas {
    pub(crate) dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    pixels: *const u8,
    pub(crate) width: usize,
    pub(crate) height: usize,
}

impl ScreenDc {
    pub(crate) fn open() -> Result<Self> {
        let screen = Self(unsafe { GetDC(None) });
        if screen.0.is_invalid() {
            bail!("the screen could not be read");
        }
        Ok(screen)
    }
}

impl Canvas {
    pub(crate) fn new(screen: &ScreenDc, width: i32, height: i32) -> Result<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut pixels = std::ptr::null_mut();
        unsafe {
            let bitmap = CreateDIBSection(Some(screen.0), &info, DIB_RGB_COLORS, &mut pixels, None, 0)
                .context("not enough memory for a screenshot")?;
            let dc = CreateCompatibleDC(Some(screen.0));
            if dc.is_invalid() || pixels.is_null() {
                let _ = DeleteObject(bitmap.into());
                bail!("the screen could not be read");
            }
            let previous = SelectObject(dc, bitmap.into());
            Ok(Self { dc, bitmap, previous, pixels: pixels.cast(), width: width as usize, height: height as usize })
        }
    }

    pub(crate) fn of_screen(x: i32, y: i32, width: i32, height: i32) -> Result<Self> {
        let screen = ScreenDc::open()?;
        let canvas = Self::new(&screen, width, height)?;
        unsafe {
            BitBlt(canvas.dc, 0, 0, width, height, Some(screen.0), x, y, SRCCOPY | CAPTUREBLT)
                .context("Windows did not allow a screenshot; the PC may be locked")?;
            let _ = GdiFlush();
        }
        Ok(canvas)
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.pixels, self.width * self.height * 4) }
    }

    fn rows(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes().chunks_exact(self.width * 4)
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.previous);
            let _ = DeleteDC(self.dc);
            let _ = DeleteObject(self.bitmap.into());
        }
    }
}

fn write_png(canvas: &Canvas, file: File) -> Result<()> {
    let mut sink = BufWriter::new(file);
    let mut encoder = png::Encoder::new(&mut sink, canvas.width as u32, canvas.height as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    let mut writer = encoder.write_header()?;
    let mut stream = writer.stream_writer()?;
    let mut line = vec![0u8; canvas.width * 3];
    for row in canvas.rows() {
        for (rgb, bgra) in line.as_chunks_mut::<3>().0.iter_mut().zip(row.as_chunks::<4>().0) {
            *rgb = [bgra[2], bgra[1], bgra[0]];
        }
        stream.write_all(&line)?;
    }
    stream.finish()?;
    writer.finish()?;
    sink.flush()?;
    Ok(())
}

fn capture_into(folder: &Path) -> Result<PathBuf> {
    let canvas = {
        let _dpi = DpiScope::physical_pixels();
        let metric = |index| unsafe { GetSystemMetrics(index) };
        let (x, y) = (metric(SM_XVIRTUALSCREEN), metric(SM_YVIRTUALSCREEN));
        let (width, height) = (metric(SM_CXVIRTUALSCREEN), metric(SM_CYVIRTUALSCREEN));
        if width <= 0 || height <= 0 {
            bail!("no screen is active");
        }
        Canvas::of_screen(x, y, width, height)?
    };
    fs::create_dir_all(folder).with_context(|| format!("cannot create {}", folder.display()))?;
    let path = folder.join(format!("Screenshot_{}.png", chrono::Local::now().format("%Y-%m-%d_%H-%M-%S-%3f")));
    let file = File::create_new(&path).with_context(|| format!("cannot save {}", path.display()))?;
    if let Err(error) = write_png(&canvas, file) {
        let _ = fs::remove_file(&path);
        return Err(error.context("the screenshot could not be saved"));
    }
    Ok(path)
}

pub fn screenshot() -> Result<PathBuf> {
    capture_into(&known_folder(&FOLDERID_Pictures)?.join("Nova Screenshots"))
}

pub fn lock() -> Result<()> {
    unsafe { LockWorkStation() }.context("Windows did not lock the PC")
}

pub fn show_desktop() -> Result<()> {
    let _com = ComScope::enter()?;
    unsafe {
        let shell: IShellDispatch = CoCreateInstance(&Shell, None, CLSCTX_ALL).context("the Windows desktop is not responding")?;
        shell.MinimizeAll().context("the windows could not be minimised")
    }
}

fn enable_shutdown_privilege() -> Result<()> {
    let mut token = HANDLE::default();
    unsafe {
        OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token)?;
        let token = OwnedHandle(token);
        let mut id = LUID::default();
        LookupPrivilegeValueW(None, SE_SHUTDOWN_NAME, &mut id)?;
        let privileges =
            TOKEN_PRIVILEGES { PrivilegeCount: 1, Privileges: [LUID_AND_ATTRIBUTES { Luid: id, Attributes: SE_PRIVILEGE_ENABLED }] };
        SetLastError(WIN32_ERROR(0));
        AdjustTokenPrivileges(token.0, false, Some(&privileges), 0, None, None)?;
        if GetLastError() == ERROR_NOT_ALL_ASSIGNED {
            bail!("this Windows account is not allowed to shut down the PC");
        }
    }
    Ok(())
}

fn enter_modern_standby() -> Result<()> {
    const DISPLAY_OFF: isize = 2;
    unsafe {
        let window = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            PCWSTR::null(),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            Some(HWND_MESSAGE),
            None,
            None,
            None,
        )?;
        SendMessageW(window, WM_SYSCOMMAND, Some(WPARAM(SC_MONITORPOWER as usize)), Some(LPARAM(DISPLAY_OFF)));
        let _ = DestroyWindow(window);
    }
    Ok(())
}

pub fn power(action: PowerAction) -> Result<()> {
    enable_shutdown_privilege()?;
    let reason = SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_MINOR_OTHER | SHTDN_REASON_FLAG_PLANNED;
    match action {
        PowerAction::Shutdown => unsafe { ExitWindowsEx(EWX_POWEROFF, reason) }.context("Windows refused to shut down"),
        PowerAction::Restart => unsafe { ExitWindowsEx(EWX_REBOOT, reason) }.context("Windows refused to restart"),
        PowerAction::Sleep => {
            let mut abilities = SYSTEM_POWER_CAPABILITIES::default();
            let known = unsafe { GetPwrCapabilities(&mut abilities) };
            if known && abilities.AoAc && !abilities.SystemS3 {
                return enter_modern_standby().context("Windows refused to sleep");
            }
            if !unsafe { SetSuspendState(false, false, false) } {
                bail!("Windows refused to sleep: {}", windows::core::Error::from_thread().message());
            }
            Ok(())
        }
    }
}

#[derive(Clone, Copy, Default)]
struct CpuTimes {
    idle: u64,
    total: u64,
}

impl CpuTimes {
    fn now() -> Option<Self> {
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)) }.ok()?;
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        Some(Self { idle: ticks(idle), total: ticks(kernel) + ticks(user) })
    }

    fn load_since(self, earlier: Self) -> Option<f32> {
        let total = self.total.checked_sub(earlier.total).filter(|t| *t > 0)?;
        let idle = self.idle.saturating_sub(earlier.idle).min(total);
        Some(((total - idle) as f64 * 100.0 / total as f64) as f32)
    }
}

pub struct StatusReader {
    times: CpuTimes,
    cpu: f32,
    system_drive: HSTRING,
}

impl Default for StatusReader {
    fn default() -> Self {
        Self::new()
    }
}

impl StatusReader {
    pub fn new() -> Self {
        let mut buffer = [0u16; 260];
        let length = unsafe { GetSystemWindowsDirectoryW(Some(&mut buffer)) } as usize;
        let system_drive = if (3..buffer.len()).contains(&length) { HSTRING::from_wide(&buffer[..3]) } else { HSTRING::from("C:\\") };
        Self { times: CpuTimes::now().unwrap_or_default(), cpu: 0.0, system_drive }
    }

    pub fn read(&mut self) -> Status {
        if let Some(now) = CpuTimes::now()
            && let Some(load) = now.load_since(self.times)
        {
            self.cpu = load;
            self.times = now;
        }
        let mut memory = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
        let ram = match unsafe { GlobalMemoryStatusEx(&mut memory) } {
            Ok(()) if memory.ullTotalPhys > 0 => {
                (memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys) as f64 * 100.0 / memory.ullTotalPhys as f64) as f32
            }
            _ => 0.0,
        };
        let mut supply = SYSTEM_POWER_STATUS::default();
        let (battery, charging) = match unsafe { GetSystemPowerStatus(&mut supply) } {
            Ok(()) => battery_state(supply.BatteryFlag, supply.BatteryLifePercent),
            Err(_) => (None, false),
        };
        let mut free = 0u64;
        let _ = unsafe { GetDiskFreeSpaceExW(&self.system_drive, Some(&mut free), None, None) };
        Status {
            cpu: self.cpu,
            ram,
            battery,
            charging,
            disk_free_gb: free as f64 / (1u64 << 30) as f64,
            uptime_minutes: unsafe { GetTickCount64() } / 60_000,
        }
    }
}

pub fn battery() -> (Option<u8>, bool) {
    let mut supply = SYSTEM_POWER_STATUS::default();
    match unsafe { GetSystemPowerStatus(&mut supply) } {
        Ok(()) => battery_state(supply.BatteryFlag, supply.BatteryLifePercent),
        Err(_) => (None, false),
    }
}

pub fn downloads_folder() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads).ok()
}

pub fn plugged_in() -> bool {
    const ON_BATTERY: u8 = 0;
    let mut supply = SYSTEM_POWER_STATUS::default();
    unsafe { GetSystemPowerStatus(&mut supply) }.is_err() || supply.ACLineStatus != ON_BATTERY
}

fn battery_state(flag: u8, percent: u8) -> (Option<u8>, bool) {
    const CHARGING: u8 = 8;
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    if percent > 100 || flag != UNKNOWN && flag & NO_BATTERY != 0 {
        return (None, false);
    }
    (Some(percent), flag != UNKNOWN && flag & CHARGING != 0)
}

pub fn installed_apps() -> Vec<(String, String)> {
    match enumerate_apps() {
        Ok(apps) => apps,
        Err(error) => {
            tracing::warn!("installed apps could not be listed: {error:#}");
            Vec::new()
        }
    }
}

fn enumerate_apps() -> Result<Vec<(String, String)>> {
    let _com = ComScope::enter()?;
    let name_of = |item: &IShellItem, form: SIGDN| unsafe { item.GetDisplayName(form) }.ok().and_then(take_string);
    let mut apps = Vec::new();
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        loop {
            let mut next = [None];
            let mut count = 0;
            items.Next(&mut next, Some(&mut count))?;
            let [Some(item)] = next else { break };
            if let (Some(name), Some(id)) = (name_of(&item, SIGDN_NORMALDISPLAY), name_of(&item, SIGDN_PARENTRELATIVEPARSING))
                && !name.trim().is_empty()
                && !id.is_empty()
            {
                apps.push((name, id));
            }
        }
    }
    Ok(apps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(launch: Launch, process: Option<&'static str>) -> App {
        App { id: "sample".into(), launch, process }
    }

    #[test]
    fn only_browser_web_apps_are_started_with_a_page() {
        let chrome = Path::new("C:\\Program Files\\Google\\Chrome\\Application\\chrome_proxy.exe");
        assert!(is_web_app(chrome, " --profile-directory=Default --app-id=cinhimbnkkaeohfgghhklpknlkffjgod"));
        assert!(!is_web_app(chrome, "--profile-directory=Default"));
        assert!(!is_web_app(chrome, "--app-id="));
        assert!(!is_web_app(Path::new("C:\\Tools\\other.exe"), "--app-id=abc"));
        assert!(!open_in_app(&app(Launch::Url("https://music.youtube.com"), None), "https://music.youtube.com/watch?v=x").unwrap());
        assert!(
            !open_in_app(&app(Launch::AppId("Jarvis.NoSuchApp_7f3a!App".into()), None), "https://music.youtube.com/watch?v=x").unwrap()
        );
        assert!(open_in_app(&app(Launch::AppId("Jarvis.NoSuchApp_7f3a!App".into()), None), "file:///c:/x").is_err());
    }

    #[test]
    #[ignore = "opens the installed YouTube Music app on this PC"]
    fn a_new_song_replaces_the_one_in_the_installed_app() {
        let index = crate::nlu::apps::AppIndex::new(installed_apps());
        let music = index.named(crate::nlu::apps::MUSIC).cloned().unwrap();
        let Launch::AppId(id) = music.launch.clone() else { panic!("YouTube Music is not installed as an app") };
        let _com = ComScope::enter().unwrap();
        assert!(windows_with_id(&id).is_empty(), "the app is already open; close it first");
        let settle = || std::thread::sleep(Duration::from_secs(6));
        assert!(open_in_app(&music, "https://music.youtube.com/search?q=first").unwrap());
        settle();
        let first = windows_with_id(&id);
        assert_eq!(first.len(), 1);
        assert!(open_in_app(&music, "https://music.youtube.com/search?q=second").unwrap());
        settle();
        let second = windows_with_id(&id);
        assert_eq!(second.len(), 1);
        assert_ne!(first, second);
        assert_eq!(close(&music).unwrap(), Closed::Closed);
        assert!(windows_with_id(&id).is_empty());
    }

    #[test]
    fn missing_apps_are_errors_not_popups() {
        for target in [
            Launch::Shell("jarvis-no-such-program-7f3a"),
            Launch::Shell("jarvis-no-such-protocol-7f3a:"),
            Launch::AppId("Jarvis.NoSuchApp_7f3a!App".into()),
            Launch::AppId(" ".into()),
            Launch::HomeFolder("Nowhere"),
        ] {
            assert!(launch(&app(target.clone(), None)).is_err(), "{target:?}");
        }
    }

    #[test]
    fn only_web_addresses_are_accepted() {
        for bad in ["file:///C:/Windows/System32/calc.exe", "calc.exe", "javascript:alert(1)", "ms-settings:", "C:\\x.exe", ""] {
            assert!(checked_url(bad).is_err(), "{bad}");
        }
        assert_eq!(checked_url(" https://example.com/a b ").unwrap().as_str(), "https://example.com/a%20b");
    }

    #[test]
    fn known_folders_exist() {
        for name in ["Desktop", "Documents", "Downloads", "Pictures", "Videos", "Music"] {
            assert!(home_folder(name).unwrap().is_absolute());
        }
    }

    #[test]
    fn closing_is_limited_to_named_processes() {
        let named = |id: &str, launch: Launch| App { id: id.into(), launch, process: None };
        assert!(close(&named("youtube", Launch::Url("https://www.youtube.com"))).is_err());
        assert_eq!(close(&named("jarvis no such app 7f3a", Launch::AppId(String::new()))).unwrap(), Closed::NotRunning);
        assert_eq!(
            close(&named("jarvis no such app 7f3a", Launch::AppId("C:\\Tools\\jarvis-no-such-7f3a.exe".into()))).unwrap(),
            Closed::NotRunning
        );
        assert_eq!(close(&app(Launch::Shell("x"), Some("jarvis-no-such-7f3a.exe"))).unwrap(), Closed::NotRunning);
    }

    #[test]
    #[ignore = "opens and closes Character Map on this PC"]
    fn a_program_nova_does_not_know_is_closed_by_name_or_title() {
        for name in ["charmap", "Character Map"] {
            let _com = ComScope::enter().unwrap();
            assert!(windows_named(name).is_empty(), "Character Map is already open; close it first");
            let mut child = Command::new("charmap.exe").spawn().unwrap();
            let opened = Instant::now();
            while windows_named(name).is_empty() && opened.elapsed() < Duration::from_secs(10) {
                std::thread::sleep(Duration::from_millis(100));
            }
            assert_eq!(close(&App::running(name)).unwrap(), Closed::Closed);
            assert!(windows_named(name).is_empty());
            let _ = child.wait();
        }
        assert_eq!(close(&App::running("Character Map")).unwrap(), Closed::NotRunning);
    }

    #[test]
    fn any_program_is_found_by_its_own_name_and_shared_hosts_are_left_alone() {
        assert_eq!(own_image("x", Some(Path::new("C:\\Program Files\\Steam\\steam.exe"))), Some("steam.exe".into()));
        assert_eq!(own_image("{6D809377-6AF0-444B-8957-A3773F02200E}\\OBS\\obs64.exe", None), Some("obs64.exe".into()));
        assert_eq!(own_image("x", Some(Path::new("C:\\Windows\\explorer.exe"))), None);
        assert_eq!(own_image("x", Some(Path::new("C:\\Program Files\\Google\\Chrome\\Application\\chrome_proxy.exe"))), None);
        assert_eq!(own_image("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", None), None);
        assert!(image_is("obs64.exe", "OBS") && image_is("Steam.exe", "steam") && image_is("Code.exe", "code"));
        assert!(!image_is("chrome.exe", "ch") && !image_is("steamwebhelper.exe", "steam") && !image_is("notepad++.exe", "note"));
        assert!(title_is("notes.txt - Notepad", "notepad") && title_is("Calculator", "calculator") && title_is("Inbox | Slack", "slack"));
        assert!(
            !title_is("Steam Store - Google Chrome", "steam")
                && !title_is("How to close Notepad - Search", "notepad")
                && !title_is("x", "")
        );
    }

    #[test]
    fn steps_stay_in_range() {
        assert_eq!(stepped(95, true, 10), 100);
        assert_eq!(stepped(4, false, 10), 0);
        assert_eq!(stepped(50, true, 10), 60);
    }

    #[test]
    fn volume_round_trips_without_changing_it() {
        let Ok((level, muted)) = with_volume(|e| Ok((read_percent(e)?, unsafe { e.GetMute()? }.as_bool()))) else { return };
        if !muted {
            assert_eq!(set_volume(level).unwrap(), level);
        }
        assert_eq!(with_volume(read_percent).unwrap(), level);
    }

    #[test]
    fn brightness_round_trips_or_explains() {
        let panel = Panel::connect().unwrap();
        match panel.level() {
            Ok(level) => {
                assert_eq!(set_brightness(level).unwrap(), level);
                assert_eq!(panel.level().unwrap(), level);
            }
            Err(error) => assert!(error.to_string().contains("brightness"), "{error:#}"),
        }
    }

    #[test]
    fn screenshot_is_a_valid_png_of_the_whole_desktop() {
        let folder = tempfile::tempdir().unwrap();
        let path = capture_into(&folder.path().join("shots")).unwrap();
        let decoder = png::Decoder::new(std::io::BufReader::new(File::open(path).unwrap()));
        let mut reader = decoder.read_info().unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        let _dpi = DpiScope::physical_pixels();
        assert_eq!(reader.info().width as i32, unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) });
        assert_eq!(reader.info().height as i32, unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) });
    }

    #[test]
    fn status_is_plausible() {
        let mut reader = StatusReader::new();
        std::thread::sleep(Duration::from_millis(300));
        let status = reader.read();
        assert!((0.0..=100.0).contains(&status.cpu));
        assert!(status.ram > 1.0 && status.ram <= 100.0);
        assert!(status.disk_free_gb > 0.0);
        assert!(status.battery.is_none_or(|b| b <= 100));
    }

    #[test]
    fn battery_flags_are_read_correctly() {
        assert_eq!(battery_state(128, 255), (None, false));
        assert_eq!(battery_state(8, 40), (Some(40), true));
        assert_eq!(battery_state(0, 60), (Some(60), false));
        assert_eq!(battery_state(255, 60), (Some(60), false));
    }

    #[test]
    fn cpu_load_uses_deltas() {
        let a = CpuTimes { idle: 100, total: 200 };
        assert_eq!(CpuTimes { idle: 150, total: 300 }.load_since(a), Some(50.0));
        assert_eq!(a.load_since(a), None);
    }

    #[test]
    fn installed_apps_can_be_resolved_again() {
        let apps = installed_apps();
        assert!(apps.len() > 5);
        let _com = ComScope::enter().unwrap();
        let resolved = apps.iter().filter(|(_, id)| ItemIdList::parse(&HSTRING::from(format!("shell:AppsFolder\\{id}"))).is_ok()).count();
        assert_eq!(resolved, apps.len());
    }
}
