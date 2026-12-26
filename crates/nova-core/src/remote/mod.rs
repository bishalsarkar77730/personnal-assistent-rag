use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};

use anyhow::Result;
use parking_lot::Mutex;
use windows::Win32::System::Power::{ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState};

use crate::desk::Area;
use crate::screen::{SharedCom, encode_piece};
use crate::system::DpiScope;

pub mod frame;
pub mod grab;
pub mod hands;

use frame::{FINE, Head, Pace, Sent, pack};
use grab::Screen;
use hands::Hand;

const LOOK: Duration = Duration::from_millis(40);
const BETWEEN: Duration = Duration::from_millis(40);
const NO_ROOM: Duration = Duration::from_millis(6);
const TRY_AGAIN: Duration = Duration::from_millis(500);

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Away {
    NotAllowed,
    Stopped,
    Hidden,
    Closed,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shown {
    Frame(Vec<u8>),
    On { width: usize, height: usize, monitor: usize, monitors: usize },
    Off(Away),
}

pub trait Viewer: Send + Sync + 'static {
    fn show(&self, shown: Shown);
    fn allowed(&self) -> bool;
    fn watching(&self, on: bool);
}

struct Shared {
    viewer: Box<dyn Viewer>,
    turn: AtomicU64,
    watchers: AtomicUsize,
    pace: Mutex<Pace>,
    area: Mutex<Option<Area>>,
    telling: Mutex<()>,
}

impl Shared {
    fn tell(&self, turn: u64, shown: Shown) {
        let _one_at_a_time = self.telling.lock();
        if self.turn.load(Ordering::SeqCst) == turn {
            self.viewer.show(shown);
        }
    }
}

pub struct Remote {
    shared: Arc<Shared>,
    hands: Mutex<Option<Sender<Hand>>>,
}

impl Remote {
    pub fn new(viewer: impl Viewer) -> Self {
        let shared = Shared {
            viewer: Box::new(viewer),
            turn: AtomicU64::new(0),
            watchers: AtomicUsize::new(0),
            pace: Mutex::default(),
            area: Mutex::new(None),
            telling: Mutex::default(),
        };
        Self { shared: Arc::new(shared), hands: Mutex::new(None) }
    }

    pub fn open(&self, monitor: usize) -> Result<()> {
        let turn = self.shared.turn.fetch_add(1, Ordering::SeqCst) + 1;
        if !self.shared.viewer.allowed() {
            self.shared.viewer.show(Shown::Off(Away::NotAllowed));
            return Ok(());
        }
        *self.shared.pace.lock() = Pace::default();
        let shared = self.shared.clone();
        let mut hands = self.hands.lock();
        if hands.is_none() {
            let shared = self.shared.clone();
            *hands = Some(hands::start(move || *shared.area.lock())?);
        }
        std::thread::Builder::new().name("remote-eyes".into()).spawn(move || {
            if shared.watchers.fetch_add(1, Ordering::SeqCst) == 0 {
                shared.viewer.watching(true);
            }
            let away = watch(&shared, turn, monitor);
            shared.tell(turn, Shown::Off(away));
            if shared.watchers.fetch_sub(1, Ordering::SeqCst) == 1 {
                *shared.area.lock() = None;
                shared.viewer.watching(false);
            }
        })?;
        Ok(())
    }

    pub fn close(&self) {
        self.shared.turn.fetch_add(1, Ordering::SeqCst);
        *self.hands.lock() = None;
    }

    pub fn stop(&self) {
        if self.shared.watchers.load(Ordering::SeqCst) > 0 {
            self.close();
            self.shared.viewer.show(Shown::Off(Away::Stopped));
        }
    }

    pub fn seen(&self, number: u32) {
        self.shared.pace.lock().seen(number, Instant::now());
    }

    pub fn hand(&self, act: Hand) {
        if self.shared.area.lock().is_none() || !self.shared.viewer.allowed() {
            return;
        }
        if let Some(hands) = self.hands.lock().as_ref() {
            let _ = hands.send(act);
        }
    }
}

impl Drop for Remote {
    fn drop(&mut self) {
        self.close();
    }
}

struct StayAwake;

impl StayAwake {
    fn begin() -> Self {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_DISPLAY_REQUIRED | ES_SYSTEM_REQUIRED) };
        Self
    }
}

impl Drop for StayAwake {
    fn drop(&mut self) {
        unsafe { SetThreadExecutionState(ES_CONTINUOUS) };
    }
}

fn watch(shared: &Shared, turn: u64, monitor: usize) -> Away {
    let _dpi = DpiScope::physical_pixels();
    let _awake = StayAwake::begin();
    let Ok(_com) = SharedCom::enter() else { return Away::Closed };
    let wanted = || shared.turn.load(Ordering::SeqCst) == turn;
    let mut hidden = false;
    while wanted() {
        if !shared.viewer.allowed() {
            return Away::NotAllowed;
        }
        let monitors = grab::monitors();
        let at = if monitor < monitors.len() { monitor } else { 0 };
        match monitors.get(at).copied().map_or_else(|| Err(anyhow::anyhow!("no screen is connected")), Screen::open) {
            Ok(mut screen) => {
                if !wanted() {
                    break;
                }
                *shared.area.lock() = Some(screen.area);
                shared.tell(turn, Shown::On { width: screen.width, height: screen.height, monitor: at, monitors: monitors.len() });
                hidden = false;
                if let Err(e) = show(shared, turn, &wanted, &mut screen) {
                    tracing::info!(reason = %format!("{e:#}"), "the screen changed, opening it again");
                }
            }
            Err(e) => {
                if !hidden {
                    tracing::info!(reason = %format!("{e:#}"), "the screen cannot be shown now");
                    shared.tell(turn, Shown::Off(Away::Hidden));
                }
                hidden = true;
                std::thread::sleep(TRY_AGAIN);
            }
        }
    }
    Away::Closed
}

fn show(shared: &Shared, turn: u64, wanted: &dyn Fn() -> bool, screen: &mut Screen) -> Result<()> {
    let mut sent = Sent::new(screen.width, screen.height);
    let mut fresh = true;
    let mut pointer = None;
    let mut last = Instant::now().checked_sub(BETWEEN);
    while wanted() && shared.viewer.allowed() {
        if !shared.pace.lock().room() {
            std::thread::sleep(NO_ROOM);
            continue;
        }
        if let Some(early) = last.and_then(|last| BETWEEN.checked_sub(last.elapsed())) {
            std::thread::sleep(early);
        }
        fresh |= screen.refresh(if fresh { Duration::ZERO } else { LOOK })?;
        let now = Instant::now();
        let mut quality = shared.pace.lock().quality();
        let mut pieces = if std::mem::take(&mut fresh) { sent.changed(&screen.pixels, quality, now) } else { Vec::new() };
        if pieces.is_empty() && shared.pace.lock().idle() {
            pieces = sent.unpolished(now);
            quality = FINE;
        }
        let cursor = grab::cursor(screen.area, screen.shrink);
        if pieces.is_empty() && cursor == pointer {
            continue;
        }
        pointer = cursor;
        let number = shared.pace.lock().send(now);
        let head = Head { number, width: screen.width, height: screen.height, cursor };
        let bytes = pack(&head, &pieces, |piece| encode_piece(sent.pixels(), screen.width, piece, quality))?;
        last = Some(now);
        shared.tell(turn, Shown::Frame(bytes));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::{Receiver, channel};

    struct Phone(Mutex<Sender<Shown>>, bool);

    impl Viewer for Phone {
        fn show(&self, shown: Shown) {
            let _ = self.0.lock().send(shown);
        }
        fn allowed(&self) -> bool {
            self.1
        }
        fn watching(&self, _: bool) {}
    }

    fn phone(allowed: bool) -> (Remote, Receiver<Shown>) {
        let (tx, rx) = channel();
        (Remote::new(Phone(Mutex::new(tx), allowed)), rx)
    }

    #[test]
    fn nothing_is_shown_without_permission() {
        let (remote, shown) = phone(false);
        remote.open(0).unwrap();
        remote.hand(Hand::Keys { s: "win".into() });
        assert_eq!(shown.recv_timeout(Duration::from_secs(1)), Ok(Shown::Off(Away::NotAllowed)));
        assert!(shown.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    #[ignore = "reads the real screen for a few seconds"]
    fn live_screen() {
        let (remote, shown) = phone(true);
        let began = Instant::now();
        remote.open(0).unwrap();
        let (mut frames, mut bytes, mut largest) = (0, 0, 0);
        while began.elapsed() < Duration::from_secs(6) {
            match shown.recv_timeout(Duration::from_millis(300)) {
                Ok(Shown::Frame(frame)) => {
                    if frames == 0 {
                        println!("first picture after {:?}, {} KB", began.elapsed(), frame.len() / 1024);
                    }
                    frames += 1;
                    bytes += frame.len();
                    largest = largest.max(frame.len());
                    remote.seen(u32::from_be_bytes([frame[2], frame[3], frame[4], frame[5]]));
                }
                Ok(other) => println!("{other:?}"),
                Err(_) => {}
            }
        }
        println!("{frames} frames, {} KB, largest {} KB", bytes / 1024, largest / 1024);
        assert!(frames > 0);
    }
}
