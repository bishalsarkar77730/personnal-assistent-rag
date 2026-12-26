use std::collections::VecDeque;
use std::time::{Duration, Instant};

use anyhow::Result;

pub const TILE: usize = 64;
pub const FINE: u8 = 85;
const FIRST: u8 = 55;
const ROUGHEST: u8 = 28;
const BEST_MOVING: u8 = 72;
const IN_FLIGHT: usize = 2;
const CALM: Duration = Duration::from_millis(400);
const POLISHED_AT_ONCE: usize = 80;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

#[derive(Clone, Copy)]
struct Tile {
    quality: u8,
    changed: Instant,
}

pub struct Sent {
    width: usize,
    height: usize,
    pixels: Vec<u8>,
    tiles: Vec<Option<Tile>>,
}

impl Sent {
    pub fn new(width: usize, height: usize) -> Self {
        Self { width, height, pixels: vec![0; width * height * 4], tiles: vec![None; width.div_ceil(TILE) * height.div_ceil(TILE)] }
    }

    fn columns(&self) -> usize {
        self.width.div_ceil(TILE)
    }

    pub fn changed(&mut self, now: &[u8], quality: u8, at: Instant) -> Vec<Piece> {
        let columns = self.columns();
        let mut different: Vec<bool> = self.tiles.iter().map(Option::is_none).collect();
        let row = self.width * 4;
        for (y, (new, old)) in now.chunks_exact(row).zip(self.pixels.chunks_exact(row)).enumerate() {
            if new == old {
                continue;
            }
            let first = y / TILE * columns;
            for (seen, (a, b)) in different[first..].iter_mut().zip(new.chunks(TILE * 4).zip(old.chunks(TILE * 4))) {
                *seen = *seen || a != b;
            }
        }
        self.pixels.copy_from_slice(now);
        self.mark(&different, Tile { quality, changed: at })
    }

    pub fn unpolished(&mut self, at: Instant) -> Vec<Piece> {
        let mut left = POLISHED_AT_ONCE;
        let rough: Vec<bool> = self
            .tiles
            .iter()
            .map(|tile| {
                let wanted = left > 0 && tile.is_some_and(|t| t.quality < FINE && at.duration_since(t.changed) >= CALM);
                left -= usize::from(wanted);
                wanted
            })
            .collect();
        self.mark(&rough, Tile { quality: FINE, changed: at })
    }

    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    fn mark(&mut self, wanted: &[bool], as_tile: Tile) -> Vec<Piece> {
        for (tile, _) in self.tiles.iter_mut().zip(wanted).filter(|(_, wanted)| **wanted) {
            *tile = Some(as_tile);
        }
        let limit = |v: usize, most: usize| (v * TILE).min(most);
        gather(wanted, self.columns())
            .into_iter()
            .map(|p| {
                let (x, y) = (p.x * TILE, p.y * TILE);
                Piece { x, y, width: limit(p.x + p.width, self.width) - x, height: limit(p.y + p.height, self.height) - y }
            })
            .collect()
    }
}

fn gather(wanted: &[bool], columns: usize) -> Vec<Piece> {
    let mut left = wanted.to_vec();
    let rows = wanted.len() / columns.max(1);
    let mut pieces = Vec::new();
    for at in 0..wanted.len() {
        if !left[at] {
            continue;
        }
        let (x, y) = (at % columns, at / columns);
        let width = left[at..(y + 1) * columns].iter().take_while(|w| **w).count();
        let height = 1 + (y + 1..rows).take_while(|row| left[row * columns + x..][..width].iter().all(|w| *w)).count();
        for row in y..y + height {
            left[row * columns + x..][..width].fill(false);
        }
        pieces.push(Piece { x, y, width, height });
    }
    pieces
}

pub struct Pace {
    quality: u8,
    waiting: VecDeque<(u32, Instant)>,
    next: u32,
}

impl Default for Pace {
    fn default() -> Self {
        Self { quality: FIRST, waiting: VecDeque::new(), next: 1 }
    }
}

impl Pace {
    pub fn quality(&self) -> u8 {
        self.quality
    }

    pub fn room(&self) -> bool {
        self.waiting.len() < IN_FLIGHT
    }

    pub fn idle(&self) -> bool {
        self.waiting.is_empty()
    }

    pub fn send(&mut self, at: Instant) -> u32 {
        let number = self.next;
        self.next = self.next.wrapping_add(1);
        self.waiting.push_back((number, at));
        number
    }

    pub fn seen(&mut self, number: u32, at: Instant) {
        let Some(place) = self.waiting.iter().position(|(n, _)| *n == number) else { return };
        let took = at.duration_since(self.waiting[place].1).as_millis();
        self.waiting.drain(..=place);
        self.quality = match took {
            0..140 => self.quality.saturating_add(4),
            140..280 => self.quality,
            280..600 => self.quality.saturating_sub(5),
            _ => self.quality.saturating_sub(14),
        }
        .clamp(ROUGHEST, BEST_MOVING);
    }
}

pub struct Head {
    pub number: u32,
    pub width: usize,
    pub height: usize,
    pub cursor: Option<(i16, i16)>,
}

pub fn pack(head: &Head, pieces: &[Piece], mut draw: impl FnMut(Piece) -> Result<Vec<u8>>) -> Result<Vec<u8>> {
    let short = |v: usize| (v as u16).to_be_bytes();
    let mut out = vec![1, u8::from(head.cursor.is_some())];
    let (x, y) = head.cursor.unwrap_or_default();
    out.extend(head.number.to_be_bytes());
    out.extend([short(head.width), short(head.height), x.to_be_bytes(), y.to_be_bytes(), short(pieces.len())].concat());
    for piece in pieces {
        let jpeg = draw(*piece)?;
        out.extend([piece.x, piece.y, piece.width, piece.height].map(short).concat());
        out.extend((jpeg.len() as u32).to_be_bytes());
        out.extend(jpeg);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint(pixels: &mut [u8], width: usize, x: usize, y: usize) {
        pixels[(y * width + x) * 4] = 255;
    }

    #[test]
    fn only_what_changed_is_sent_and_later_sharpened() {
        let (width, height) = (300, 200);
        let mut sent = Sent::new(width, height);
        let mut now = vec![0; width * height * 4];
        let start = Instant::now();
        assert_eq!(sent.changed(&now, 40, start), [Piece { x: 0, y: 0, width, height }]);
        assert!(sent.changed(&now, 40, start).is_empty());
        paint(&mut now, width, 70, 10);
        paint(&mut now, width, 299, 199);
        let pieces = sent.changed(&now, 40, start + CALM);
        assert_eq!(pieces, [Piece { x: 64, y: 0, width: 64, height: 64 }, Piece { x: 256, y: 192, width: 44, height: 8 }]);
        let calm = sent.unpolished(start + CALM);
        assert_eq!(calm.iter().map(|p| p.width * p.height).sum::<usize>(), width * height - 64 * 64 - 44 * 8);
        assert_eq!(sent.unpolished(start + CALM * 2), pieces);
        assert!(sent.unpolished(start + CALM * 9).is_empty());
    }

    #[test]
    fn neighbours_travel_together() {
        let wanted = [true, true, false, true, true, false, false, false, true].to_vec();
        let pieces = gather(&wanted, 3);
        assert_eq!(pieces, [Piece { x: 0, y: 0, width: 2, height: 2 }, Piece { x: 2, y: 2, width: 1, height: 1 }]);
    }

    #[test]
    fn a_slow_connection_gets_rougher_pictures_and_never_a_queue() {
        let mut pace = Pace::default();
        let mut now = Instant::now();
        for _ in 0..20 {
            let first = pace.send(now);
            let second = pace.send(now);
            assert!(!pace.room());
            now += Duration::from_millis(900);
            pace.seen(first, now);
            assert!(pace.room());
            pace.seen(second, now);
        }
        assert_eq!(pace.quality(), ROUGHEST);
        for _ in 0..40 {
            let number = pace.send(now);
            now += Duration::from_millis(30);
            pace.seen(number, now);
        }
        assert_eq!(pace.quality(), BEST_MOVING);
        pace.seen(999, now);
        assert!(pace.idle());
    }

    #[test]
    fn frames_have_a_fixed_layout() {
        let head = Head { number: 7, width: 1920, height: 1080, cursor: Some((5, -1)) };
        let bytes = pack(&head, &[Piece { x: 64, y: 0, width: 64, height: 56 }], |_| Ok(vec![9, 9])).unwrap();
        assert_eq!(bytes, [1, 1, 0, 0, 0, 7, 7, 128, 4, 56, 0, 5, 255, 255, 0, 1, 0, 64, 0, 0, 0, 64, 0, 56, 0, 0, 0, 2, 9, 9]);
    }
}
