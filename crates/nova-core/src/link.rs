use std::collections::HashMap;
use std::future::Future;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use aws_lc_rs::constant_time::verify_slices_are_equal;
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::runtime::Handle;
use tokio::sync::{Notify, oneshot, watch};
use tokio::task::JoinHandle;

use crate::config::{load_json, save_json};
use crate::remote::Remote;

pub mod firewall;
mod identity;
mod net;
mod outbox;
mod server;
mod wire;

#[doc(hidden)]
pub use identity::Keys;
#[doc(hidden)]
pub use wire::pair_code;

use outbox::{End, Outbox};

pub const PORT: u16 = 47600;
pub const LAST_PORT: u16 = 47609;

const DOORS: usize = 16;
const DOORS_PER_ADDRESS: usize = 4;
const STRIKES: u32 = 5;
const STRIKE_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quick {
    VolumeUp,
    VolumeDown,
    Mute,
    PlayPause,
    Next,
    Previous,
    BrightnessUp,
    BrightnessDown,
    Lock,
    ShowDesktop,
    Screenshot,
}

impl Quick {
    pub const ALL: [Self; 11] = [
        Self::VolumeUp,
        Self::VolumeDown,
        Self::Mute,
        Self::PlayPause,
        Self::Next,
        Self::Previous,
        Self::BrightnessUp,
        Self::BrightnessDown,
        Self::Lock,
        Self::ShowDesktop,
        Self::Screenshot,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::VolumeUp => "volume_up",
            Self::VolumeDown => "volume_down",
            Self::Mute => "mute",
            Self::PlayPause => "play_pause",
            Self::Next => "next",
            Self::Previous => "previous",
            Self::BrightnessUp => "brightness_up",
            Self::BrightnessDown => "brightness_down",
            Self::Lock => "lock",
            Self::ShowDesktop => "show_desktop",
            Self::Screenshot => "screenshot",
        }
    }

    pub fn parse(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|q| q.name() == name)
    }
}

#[derive(Clone, PartialEq, Eq)]
pub enum Order {
    Say(String),
    Answer(bool),
    Stop,
    Rest(Duration),
    OpenFile(String),
    Do(Quick),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Did {
    pub value: Option<u8>,
    pub error: Option<String>,
}

impl Did {
    pub fn failed(error: impl Into<String>) -> Self {
        Self { value: None, error: Some(error.into()) }
    }
}

pub trait Host: Send + Sync + 'static {
    fn greeting(&self) -> Value;
    fn order<'a>(&'a self, order: Order) -> Pin<Box<dyn Future<Output = Did> + Send + 'a>>;
    fn changed(&self, view: PhonesView);
    fn may_view(&self) -> bool {
        false
    }
    fn viewed(&self, _phone: &str, _on: bool) {}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Problem {
    Firewall,
    Port,
    NoNetwork,
    Key,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub added: i64,
    pub last_seen: Option<i64>,
    pub connected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Request {
    pub name: String,
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PhonesView {
    pub enabled: bool,
    pub name: String,
    pub addresses: Vec<String>,
    pub port: u16,
    pub adding_until: Option<i64>,
    pub problem: Option<Problem>,
    pub devices: Vec<Device>,
    pub request: Option<Request>,
}

#[doc(hidden)]
#[derive(Clone)]
pub struct Tuning {
    pub ports: Vec<u16>,
    pub discovery: u16,
    pub interface: Ipv4Addr,
    pub firewall: bool,
    pub keys: Keys,
    pub handshake: Duration,
    pub answer: Duration,
    pub settle: Duration,
    pub window: Duration,
    pub ping: Duration,
    pub dead: Duration,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            ports: (PORT..=LAST_PORT).collect(),
            discovery: PORT,
            interface: Ipv4Addr::UNSPECIFIED,
            firewall: true,
            keys: Keys::Vault,
            handshake: Duration::from_secs(10),
            answer: Duration::from_secs(90),
            settle: Duration::from_secs(1),
            window: Duration::from_secs(300),
            ping: Duration::from_secs(15),
            dead: Duration::from_secs(40),
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Phone {
    id: String,
    name: String,
    token_sha256: String,
    added: i64,
    last_seen: Option<i64>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Book {
    id: String,
    fingerprint: String,
    devices: Vec<Phone>,
}

struct Live {
    device: String,
    outbox: Arc<Outbox>,
}

#[derive(Clone, Copy)]
struct Window {
    until: Instant,
    shown: i64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Yes,
    No,
    Closed,
}

struct Pairing {
    ticket: u64,
    shown: Option<(Request, Instant)>,
    verdict: Option<oneshot::Sender<Verdict>>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    book: Book,
    port: Option<u16>,
    discovery: Option<u16>,
    problem: Option<Problem>,
    addresses: Vec<String>,
    window: Option<Window>,
    pairing: Option<Pairing>,
    tickets: u64,
    live: Vec<Live>,
}

#[derive(Default)]
struct Guard {
    doors: HashMap<IpAddr, usize>,
    strikes: HashMap<IpAddr, (u32, Instant)>,
}

struct Core {
    file: PathBuf,
    version: &'static str,
    name: String,
    host: Weak<dyn Host>,
    tuning: Tuning,
    state: Mutex<State>,
    guard: Mutex<Guard>,
    disk: Mutex<()>,
    remotes: Mutex<Vec<Weak<Remote>>>,
    connected: AtomicUsize,
    announcing: AtomicUsize,
    recheck: Notify,
    clock: Notify,
}

struct Running {
    stop: watch::Sender<bool>,
    task: JoinHandle<()>,
}

pub struct Link {
    core: Arc<Core>,
    runtime: Option<Handle>,
    running: Mutex<Option<Running>>,
}

impl Link {
    pub fn new(data_dir: &Path, version: &'static str, host: Weak<dyn Host>) -> Self {
        Self::tuned(data_dir, version, host, Tuning::default())
    }

    #[doc(hidden)]
    pub fn tuned(data_dir: &Path, version: &'static str, host: Weak<dyn Host>, tuning: Tuning) -> Self {
        let file = data_dir.join("phones.json");
        let book = load_json::<Book>(&file).unwrap_or_default();
        let core = Core {
            file,
            version,
            name: net::computer_name(),
            host,
            tuning,
            state: Mutex::new(State { book, ..State::default() }),
            guard: Mutex::default(),
            disk: Mutex::default(),
            remotes: Mutex::default(),
            connected: AtomicUsize::new(0),
            announcing: AtomicUsize::new(0),
            recheck: Notify::new(),
            clock: Notify::new(),
        };
        Self { core: Arc::new(core), runtime: Handle::try_current().ok(), running: Mutex::default() }
    }

    pub fn enable(&self, on: bool) {
        let mut running = self.running.lock();
        if on == self.core.state.lock().enabled {
            if on {
                self.core.recheck.notify_one();
            }
            return;
        }
        if on {
            let Some(runtime) = self.runtime.clone().or_else(|| Handle::try_current().ok()) else {
                tracing::error!("the phone link needs a running async runtime");
                return;
            };
            self.core.state.lock().enabled = true;
            let previous = running.take().map(|r| r.task);
            let (stop, stopped) = watch::channel(false);
            let task = runtime.spawn(server::run(self.core.clone(), stopped, previous));
            *running = Some(Running { stop, task });
        } else {
            self.core.switch_off();
            if let Some(running) = running.as_ref() {
                running.stop.send_replace(true);
            }
        }
        drop(running);
        self.core.announce();
    }

    pub fn add_phone(&self) {
        {
            let mut state = self.core.state.lock();
            if !state.enabled {
                return;
            }
            let length = self.core.tuning.window;
            let shown = net::now_ms().saturating_add(i64::try_from(length.as_millis()).unwrap_or(i64::MAX));
            state.window = Some(Window { until: Instant::now() + length, shown });
        }
        self.core.clock.notify_one();
        self.core.announce();
    }

    pub fn cancel_add(&self) {
        {
            let mut state = self.core.state.lock();
            state.window = None;
            state.decide(Verdict::Closed);
        }
        self.core.clock.notify_one();
        self.core.announce();
    }

    pub fn answer(&self, yes: bool) {
        {
            let mut state = self.core.state.lock();
            let Some(since) = state.pairing.as_ref().and_then(|p| p.shown.as_ref()).map(|(_, since)| *since) else {
                return;
            };
            if yes && since.elapsed() < self.core.tuning.settle {
                return;
            }
            state.decide(if yes { Verdict::Yes } else { Verdict::No });
        }
        self.core.announce();
    }

    pub fn remove(&self, id: &str) -> Result<()> {
        self.core.forget(id);
        let saved = self.core.save().context("the phone was removed, but the list of phones could not be saved");
        self.core.announce();
        saved
    }

    pub fn view(&self) -> PhonesView {
        self.core.view()
    }

    pub fn stop_viewing(&self) {
        for remote in self.core.remotes.lock().iter().filter_map(Weak::upgrade) {
            remote.stop();
        }
    }

    pub fn connected(&self) -> usize {
        self.core.connected.load(Ordering::Relaxed)
    }

    pub fn publish<T: Serialize + ?Sized>(&self, event: &T) {
        if self.connected() == 0 {
            return;
        }
        let Some(text) = serde_json::to_value(event).ok().and_then(wire::event) else {
            return;
        };
        for live in &self.core.state.lock().live {
            live.outbox.event(text.clone());
        }
    }

    #[doc(hidden)]
    pub fn discovery_port(&self) -> Option<u16> {
        self.core.state.lock().discovery
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        self.core.switch_off();
        if let Some(running) = self.running.get_mut() {
            running.stop.send_replace(true);
        }
    }
}

impl State {
    fn decide(&mut self, verdict: Verdict) {
        if let Some(pairing) = &mut self.pairing {
            pairing.shown = None;
            if let Some(sender) = pairing.verdict.take() {
                let _ = sender.send(verdict);
            }
        }
    }

    fn open_window(&self) -> Option<Window> {
        self.window.filter(|w| Instant::now() < w.until)
    }

    fn close_live(&mut self, device: &str, end: End) {
        self.live.retain(|live| {
            let keep = live.device != device;
            if !keep {
                live.outbox.end(end);
            }
            keep
        });
    }
}

impl Core {
    fn switch_off(&self) {
        let mut state = self.state.lock();
        state.enabled = false;
        state.port = None;
        state.discovery = None;
        state.problem = None;
        state.window = None;
        state.decide(Verdict::Closed);
        for live in state.live.drain(..) {
            live.outbox.end(End::Off);
        }
        self.connected.store(0, Ordering::Relaxed);
    }

    fn view(&self) -> PhonesView {
        let addresses = if self.state.lock().enabled { net::addresses() } else { Vec::new() };
        let state = self.state.lock();
        let problem = if !state.enabled {
            None
        } else if state.problem.is_none() && addresses.is_empty() {
            Some(Problem::NoNetwork)
        } else {
            state.problem
        };
        PhonesView {
            enabled: state.enabled,
            name: self.name.clone(),
            addresses,
            port: state.port.unwrap_or(PORT),
            adding_until: state.open_window().map(|w| w.shown),
            problem,
            devices: state
                .book
                .devices
                .iter()
                .map(|p| Device {
                    id: p.id.clone(),
                    name: p.name.clone(),
                    added: p.added,
                    last_seen: p.last_seen,
                    connected: state.live.iter().any(|l| l.device == p.id),
                })
                .collect(),
            request: state.pairing.as_ref().and_then(|p| p.shown.as_ref()).map(|(request, _)| request.clone()),
        }
    }

    fn announce(&self) {
        if self.announcing.fetch_add(1, Ordering::AcqRel) != 0 {
            return;
        }
        loop {
            let seen = self.announcing.load(Ordering::Acquire);
            if let Some(host) = self.host.upgrade() {
                host.changed(self.view());
            }
            if self.announcing.compare_exchange(seen, 0, Ordering::AcqRel, Ordering::Acquire).is_ok() {
                return;
            }
        }
    }

    fn save(&self) -> Result<()> {
        let _disk = self.disk.lock();
        let book = self.state.lock().book.clone();
        save_json(&self.file, &book)
    }

    async fn save_soon(self: &Arc<Self>) -> Result<()> {
        let core = self.clone();
        tokio::task::spawn_blocking(move || core.save()).await?
    }

    fn set_problem(&self, problem: Option<Problem>) {
        let changed = {
            let mut state = self.state.lock();
            let changed = state.enabled && state.problem != problem;
            if changed {
                state.problem = problem;
            }
            changed
        };
        if changed {
            self.announce();
        }
    }

    fn adopt(&self, fingerprint: &[u8; 32]) -> Result<()> {
        let fingerprint = wire::hex(fingerprint);
        {
            let mut state = self.state.lock();
            if state.book.fingerprint == fingerprint && !state.book.id.is_empty() {
                return Ok(());
            }
            if state.book.fingerprint != fingerprint && !state.book.devices.is_empty() {
                tracing::warn!("the phone link has a new identity, phones have to be added again");
                state.book.devices.clear();
            }
            if state.book.id.is_empty() {
                state.book.id = wire::hex(&identity::random::<16>()?);
            }
            state.book.fingerprint = fingerprint;
        }
        self.save()?;
        self.announce();
        Ok(())
    }

    fn enter(self: &Arc<Self>, address: IpAddr) -> Option<Door> {
        let mut guard = self.guard.lock();
        guard.strikes.retain(|_, (_, since)| since.elapsed() < STRIKE_WINDOW);
        if guard.strikes.get(&address).is_some_and(|(count, _)| *count >= STRIKES) || guard.doors.values().sum::<usize>() >= DOORS {
            return None;
        }
        let held = guard.doors.entry(address).or_default();
        if *held >= DOORS_PER_ADDRESS {
            return None;
        }
        *held += 1;
        Some(Door { core: self.clone(), address })
    }

    fn claim(self: &Arc<Self>) -> Result<Slot, wire::Reason> {
        let mut state = self.state.lock();
        if !state.enabled || state.open_window().is_none() {
            return Err(wire::Reason::Closed);
        }
        if state.pairing.is_some() {
            return Err(wire::Reason::Busy);
        }
        state.tickets += 1;
        let ticket = state.tickets;
        state.pairing = Some(Pairing { ticket, shown: None, verdict: None });
        Ok(Slot { core: self.clone(), ticket })
    }

    async fn approve(self: &Arc<Self>, device: &str, name: &str) -> Result<[u8; 32]> {
        let token = identity::random::<32>()?;
        let phone = Phone {
            id: device.to_owned(),
            name: name.to_owned(),
            token_sha256: wire::hex(&wire::sha256(&[&token])),
            added: net::now_ms(),
            last_seen: None,
        };
        {
            let mut state = self.state.lock();
            state.close_live(device, End::Replaced);
            state.book.devices.retain(|p| p.id != device);
            state.book.devices.push(phone);
            state.window = None;
            self.connected.store(state.live.len(), Ordering::Relaxed);
        }
        self.clock.notify_one();
        if let Err(e) = self.save_soon().await {
            self.forget(device);
            return Err(e);
        }
        Ok(token)
    }

    fn forget(&self, device: &str) {
        let mut state = self.state.lock();
        state.book.devices.retain(|p| p.id != device);
        state.close_live(device, End::Removed);
        self.connected.store(state.live.len(), Ordering::Relaxed);
    }

    fn name_of(&self, device: &str) -> String {
        self.state.lock().book.devices.iter().find(|p| p.id == device).map_or_else(|| "A phone".into(), |p| p.name.clone())
    }

    fn knows(&self, device: &str, token: &[u8]) -> bool {
        let given = wire::hex(&wire::sha256(&[token]));
        self.state
            .lock()
            .book
            .devices
            .iter()
            .find(|p| p.id == device)
            .is_some_and(|p| verify_slices_are_equal(p.token_sha256.as_bytes(), given.as_bytes()).is_ok())
    }

    fn join(self: &Arc<Self>, device: &str, outbox: &Arc<Outbox>) -> Option<Seat> {
        {
            let mut state = self.state.lock();
            if !state.enabled {
                return None;
            }
            state.book.devices.iter_mut().find(|p| p.id == device)?.last_seen = Some(net::now_ms());
            state.close_live(device, End::Replaced);
            state.live.push(Live { device: device.to_owned(), outbox: outbox.clone() });
            self.connected.store(state.live.len(), Ordering::Relaxed);
        }
        self.announce();
        Some(Seat { core: self.clone(), device: device.to_owned(), outbox: outbox.clone() })
    }

    fn welcome(&self) -> Option<String> {
        let greeting = self.host.upgrade()?.greeting();
        let port = self.state.lock().port.unwrap_or(PORT);
        Some(wire::welcome(greeting, &self.name, self.version, &net::addresses(), port))
    }

    fn tidy_window(&self) -> Option<Instant> {
        let mut state = self.state.lock();
        let until = state.window?.until;
        if Instant::now() < until {
            return Some(until);
        }
        state.window = None;
        drop(state);
        self.announce();
        None
    }

    fn look_at_network(&self) {
        let addresses = net::addresses();
        let changed = {
            let mut state = self.state.lock();
            let changed = state.addresses != addresses;
            state.addresses = addresses;
            changed
        };
        if changed {
            self.announce();
        }
    }
}

struct Door {
    core: Arc<Core>,
    address: IpAddr,
}

impl Door {
    fn strike(&self) {
        let mut guard = self.core.guard.lock();
        let (count, since) = guard.strikes.entry(self.address).or_insert((0, Instant::now()));
        *count += 1;
        *since = Instant::now();
    }
}

impl Drop for Door {
    fn drop(&mut self) {
        let mut guard = self.core.guard.lock();
        if let Some(held) = guard.doors.get_mut(&self.address) {
            *held -= 1;
            if *held == 0 {
                guard.doors.remove(&self.address);
            }
        }
    }
}

struct Slot {
    core: Arc<Core>,
    ticket: u64,
}

impl Slot {
    fn show(&self, name: &str, code: String) -> Option<oneshot::Receiver<Verdict>> {
        let (sender, receiver) = oneshot::channel();
        {
            let mut state = self.core.state.lock();
            state.open_window()?;
            let pairing = state.pairing.as_mut().filter(|p| p.ticket == self.ticket)?;
            pairing.shown = Some((Request { name: name.to_owned(), code }, Instant::now()));
            pairing.verdict = Some(sender);
        }
        self.core.announce();
        Some(receiver)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let shown = {
            let mut state = self.core.state.lock();
            if state.pairing.as_ref().is_some_and(|p| p.ticket == self.ticket) {
                state.pairing.take().is_some_and(|p| p.shown.is_some())
            } else {
                false
            }
        };
        if shown {
            self.core.announce();
        }
    }
}

struct Seat {
    core: Arc<Core>,
    device: String,
    outbox: Arc<Outbox>,
}

impl Drop for Seat {
    fn drop(&mut self) {
        self.outbox.end(End::Off);
        let left = {
            let mut state = self.core.state.lock();
            let before = state.live.len();
            state.live.retain(|l| !Arc::ptr_eq(&l.outbox, &self.outbox));
            let left = state.live.len() != before;
            if left {
                if let Some(phone) = state.book.devices.iter_mut().find(|p| p.id == self.device) {
                    phone.last_seen = Some(net::now_ms());
                }
                self.core.connected.store(state.live.len(), Ordering::Relaxed);
            }
            left
        };
        if left {
            self.core.announce();
        }
    }
}
