use std::collections::VecDeque;

use parking_lot::Mutex;
use tokio::sync::Notify;
use tokio_tungstenite::tungstenite::{Bytes, Utf8Bytes};

const MAX_EVENTS: usize = 512;
const MAX_BYTES: usize = 1024 * 1024;
const MAX_REPLIES: usize = 64;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    Removed,
    Replaced,
    Off,
}

pub enum Out {
    Welcome,
    Text(Utf8Bytes),
    Frame(Bytes),
}

struct Inner {
    replies: VecDeque<Utf8Bytes>,
    events: VecDeque<Utf8Bytes>,
    frames: VecDeque<Bytes>,
    bytes: usize,
    stale: bool,
    end: Option<End>,
}

pub struct Outbox {
    inner: Mutex<Inner>,
    wake: Notify,
    over: Notify,
}

impl Outbox {
    pub fn new() -> Self {
        let inner = Inner { replies: VecDeque::new(), events: VecDeque::new(), frames: VecDeque::new(), bytes: 0, stale: true, end: None };
        Self { inner: Mutex::new(inner), wake: Notify::new(), over: Notify::new() }
    }

    pub fn event(&self, text: Utf8Bytes) {
        let mut inner = self.inner.lock();
        if inner.stale || inner.end.is_some() {
            return;
        }
        if inner.events.len() >= MAX_EVENTS || inner.bytes + text.len() > MAX_BYTES {
            inner.events = VecDeque::new();
            inner.bytes = 0;
            inner.stale = true;
        } else {
            inner.bytes += text.len();
            inner.events.push_back(text);
        }
        drop(inner);
        self.wake.notify_one();
    }

    pub fn reply(&self, text: String) {
        let mut inner = self.inner.lock();
        if inner.end.is_some() {
            return;
        }
        if inner.replies.len() >= MAX_REPLIES {
            inner.replies.pop_front();
        }
        inner.replies.push_back(text.into());
        drop(inner);
        self.wake.notify_one();
    }

    pub fn frame(&self, frame: Vec<u8>) {
        let mut inner = self.inner.lock();
        if inner.end.is_none() {
            inner.frames.push_back(frame.into());
            drop(inner);
            self.wake.notify_one();
        }
    }

    pub fn drop_frames(&self) {
        self.inner.lock().frames.clear();
    }

    pub async fn next(&self) -> Out {
        loop {
            if let Some(out) = self.take() {
                return out;
            }
            self.wake.notified().await;
        }
    }

    fn take(&self) -> Option<Out> {
        let mut inner = self.inner.lock();
        if inner.stale {
            inner.stale = false;
            return Some(Out::Welcome);
        }
        if let Some(reply) = inner.replies.pop_front() {
            return Some(Out::Text(reply));
        }
        let Some(text) = inner.events.pop_front() else {
            return inner.frames.pop_front().map(Out::Frame);
        };
        inner.bytes -= text.len();
        Some(Out::Text(text))
    }

    pub fn end(&self, end: End) {
        self.inner.lock().end.get_or_insert(end);
        self.over.notify_one();
    }

    pub fn is_over(&self) -> bool {
        self.inner.lock().end.is_some()
    }

    pub fn is_removed(&self) -> bool {
        self.inner.lock().end == Some(End::Removed)
    }

    pub async fn ended(&self) -> End {
        loop {
            if let Some(end) = self.inner.lock().end {
                return end;
            }
            self.over.notified().await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_that_falls_behind_gets_a_fresh_welcome_instead_of_a_backlog() {
        let outbox = Outbox::new();
        outbox.event("early".into());
        assert!(matches!(outbox.take(), Some(Out::Welcome)));
        assert!(outbox.take().is_none());
        for _ in 0..MAX_EVENTS + 100 {
            outbox.event("x".into());
        }
        outbox.reply("answer".into());
        assert!(matches!(outbox.take(), Some(Out::Welcome)));
        assert!(matches!(outbox.take(), Some(Out::Text(t)) if t.as_str() == "answer"));
        assert!(outbox.take().is_none());
        outbox.event("next".into());
        assert!(matches!(outbox.take(), Some(Out::Text(t)) if t.as_str() == "next"));
    }

    #[test]
    fn large_events_are_bounded_by_size() {
        let outbox = Outbox::new();
        outbox.take();
        for _ in 0..40 {
            outbox.event("y".repeat(100_000).into());
            assert!(outbox.inner.lock().bytes <= MAX_BYTES);
        }
    }
}
