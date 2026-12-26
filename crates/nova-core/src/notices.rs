use std::collections::{HashMap, HashSet};
use std::path::Path;

const LOW: u8 = 20;
const VERY_LOW: u8 = 10;
const UNFINISHED: [&str; 7] = ["crdownload", "part", "partial", "tmp", "download", "opdownload", "!ut"];
const MOST_NAMED: usize = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    Low(u8),
    VeryLow(u8),
}

#[derive(Default)]
pub struct Battery {
    told: u8,
}

impl Battery {
    pub fn check(&mut self, percent: Option<u8>, charging: bool) -> Option<Power> {
        let percent = percent?;
        if charging || percent > LOW + 5 {
            self.told = 0;
            return None;
        }
        if percent <= VERY_LOW && self.told < 2 {
            self.told = 2;
            return Some(Power::VeryLow(percent));
        }
        if percent <= LOW && self.told < 1 {
            self.told = 1;
            return Some(Power::Low(percent));
        }
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arrived {
    Files(Vec<String>),
    Many(usize),
}

#[derive(Default)]
pub struct Downloads {
    known: Option<HashSet<String>>,
    growing: HashMap<String, u64>,
}

fn finished(name: &str) -> bool {
    let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    !UNFINISHED.contains(&ending.as_str()) && !name.starts_with('.') && !name.starts_with("~$") && !name.eq_ignore_ascii_case("desktop.ini")
}

pub fn listing(folder: &Path) -> Vec<(String, u64)> {
    let Ok(entries) = std::fs::read_dir(folder) else { return Vec::new() };
    entries
        .filter_map(|e| e.ok())
        .filter_map(|e| {
            let data = e.metadata().ok()?;
            data.is_file().then(|| (e.file_name().to_string_lossy().into_owned(), data.len()))
        })
        .collect()
}

impl Downloads {
    pub fn check(&mut self, files: Vec<(String, u64)>) -> Option<Arrived> {
        let Some(known) = &mut self.known else {
            self.known = Some(files.into_iter().map(|(name, _)| name).collect());
            return None;
        };
        let mut done = Vec::new();
        let mut waiting = HashMap::new();
        for (name, size) in &files {
            if known.contains(name) {
                continue;
            }
            if finished(name) && *size > 0 && self.growing.get(name) == Some(size) {
                known.insert(name.clone());
                done.push(name.clone());
            } else {
                waiting.insert(name.clone(), *size);
            }
        }
        let present: HashSet<&String> = files.iter().map(|(name, _)| name).collect();
        known.retain(|name| present.contains(name));
        self.growing = waiting;
        done.sort();
        match done.len() {
            0 => None,
            n if n > MOST_NAMED => Some(Arrived::Many(n)),
            _ => Some(Arrived::Files(done)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, u64)]) -> Vec<(String, u64)> {
        list.iter().map(|(n, s)| (n.to_string(), *s)).collect()
    }

    #[test]
    fn low_battery_is_said_once_per_level_and_again_after_charging() {
        let mut b = Battery::default();
        assert_eq!(b.check(Some(60), false), None);
        assert_eq!(b.check(Some(20), false), Some(Power::Low(20)));
        assert_eq!(b.check(Some(19), false), None);
        assert_eq!(b.check(Some(10), false), Some(Power::VeryLow(10)));
        assert_eq!(b.check(Some(8), false), None);
        assert_eq!(b.check(Some(9), true), None);
        assert_eq!(b.check(Some(9), false), Some(Power::VeryLow(9)));
        assert_eq!(b.check(None, false), None);
        assert_eq!(Battery::default().check(Some(15), true), None);
    }

    #[test]
    fn a_download_is_announced_when_it_stops_growing() {
        let mut d = Downloads::default();
        assert_eq!(d.check(files(&[("old.pdf", 10)])), None);
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv.crdownload", 5)])), None);
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv.crdownload", 9)])), None);
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv", 9)])), None);
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv", 12)])), None);
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv", 12)])), Some(Arrived::Files(vec!["film.mkv".into()])));
        assert_eq!(d.check(files(&[("old.pdf", 10), ("film.mkv", 12)])), None);
        assert_eq!(d.check(files(&[("film.mkv", 12), ("empty.txt", 0)])), None);
        assert_eq!(d.check(files(&[("film.mkv", 12), ("empty.txt", 0)])), None);
    }

    #[test]
    fn many_files_at_once_are_counted_not_listed() {
        let mut d = Downloads::default();
        d.check(Vec::new());
        let burst = files(&[("a.jpg", 1), ("b.jpg", 1), ("c.jpg", 1), ("~$draft.docx", 1)]);
        assert_eq!(d.check(burst.clone()), None);
        assert_eq!(d.check(burst), Some(Arrived::Many(3)));
    }
}
