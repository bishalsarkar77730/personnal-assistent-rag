use std::sync::mpsc::{Receiver, Sender, channel};

use anyhow::{Result, ensure};
use serde::Deserialize;

use crate::desk::Area;
use crate::screen::{self, Press};
use crate::system::DpiScope;

const LONGEST_TEXT: usize = 2000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Finger {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "k", rename_all = "snake_case")]
pub enum Hand {
    Move { x: u16, y: u16 },
    Down { b: Finger },
    Up { b: Finger },
    Wheel { x: i16, y: i16 },
    Text { s: String },
    Keys { s: String },
}

pub fn start(area: impl Fn() -> Option<Area> + Send + 'static) -> Result<Sender<Hand>> {
    let (tx, rx) = channel();
    std::thread::Builder::new().name("remote-hands".into()).spawn(move || work(&rx, &area))?;
    Ok(tx)
}

fn work(acts: &Receiver<Hand>, area: &dyn Fn() -> Option<Area>) {
    let _dpi = DpiScope::physical_pixels();
    let mut press = Press::default();
    let mut next = acts.recv().ok();
    while let Some(act) = next.take() {
        next = acts.try_recv().ok();
        let passed = matches!((&act, &next), (Hand::Move { .. }, Some(Hand::Move { .. })));
        if !passed && let Err(e) = carry_out(&act, &mut press, area()) {
            tracing::debug!(error = %format!("{e:#}"), "a remote action did not work");
        }
        if next.is_none() {
            next = acts.recv().ok();
        }
    }
}

pub fn place(area: Area, x: u16, y: u16) -> (i32, i32) {
    let along =
        |start: i32, size: i32, share: u16| start + (i64::from(share) * i64::from((size - 1).max(0)) + 32_767).div_euclid(65_535) as i32;
    (along(area.x, area.width, x), along(area.y, area.height, y))
}

fn carry_out(act: &Hand, press: &mut Press, area: Option<Area>) -> Result<()> {
    match act {
        Hand::Move { x, y } => match area {
            Some(area) => {
                let (x, y) = place(area, *x, *y);
                screen::glide(x, y)
            }
            None => Ok(()),
        },
        Hand::Down { b } => press.down(*b),
        Hand::Up { b } => press.up(*b),
        Hand::Wheel { x, y } => screen::wheel(*x, *y),
        Hand::Text { s } => {
            ensure!(s.chars().count() <= LONGEST_TEXT, "too much text at once");
            screen::write_text(s)
        }
        Hand::Keys { s } => screen::press_keys(s),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_screen_can_be_reached() {
        let area = Area { x: -1920, y: 100, width: 1920, height: 1080 };
        assert_eq!(place(area, 0, 0), (-1920, 100));
        assert_eq!(place(area, u16::MAX, u16::MAX), (-1, 1179));
        assert_eq!(place(area, 32_768, 32_768), (-960, 640));
    }

    #[test]
    fn actions_are_read() {
        let read = |text: &str| serde_json::from_str::<Hand>(text).ok();
        assert_eq!(read(r#"{"k":"move","x":1,"y":65535}"#), Some(Hand::Move { x: 1, y: 65535 }));
        assert_eq!(read(r#"{"k":"down","b":"right"}"#), Some(Hand::Down { b: Finger::Right }));
        assert_eq!(read(r#"{"k":"wheel","x":0,"y":-120}"#), Some(Hand::Wheel { x: 0, y: -120 }));
        assert_eq!(read(r#"{"k":"keys","s":"ctrl+c"}"#), Some(Hand::Keys { s: "ctrl+c".into() }));
        assert_eq!(read(r#"{"k":"move","x":70000,"y":1}"#), None);
        assert_eq!(read(r#"{"k":"run","s":"cmd"}"#), None);
    }
}
