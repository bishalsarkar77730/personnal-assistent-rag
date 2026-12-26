use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Ai,
    OnPc,
    Learned,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Usage {
    pub day: String,
    pub ai_today: u64,
    pub on_pc_today: u64,
    pub learned_today: u64,
    pub ai_total: u64,
    pub on_pc_total: u64,
    pub learned_total: u64,
}

pub struct Meter {
    path: PathBuf,
    usage: Usage,
}

impl Meter {
    pub fn open(path: &Path) -> Self {
        let usage = fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path: path.to_path_buf(), usage }
    }

    fn turn(&mut self, day: &str) {
        if self.usage.day != day {
            self.usage = Usage { day: day.to_string(), ai_today: 0, on_pc_today: 0, learned_today: 0, ..self.usage.clone() };
        }
    }

    pub fn count(&mut self, kind: Kind, times: u64, day: &str) {
        if times == 0 {
            return;
        }
        self.turn(day);
        let (today, total) = match kind {
            Kind::Ai => (&mut self.usage.ai_today, &mut self.usage.ai_total),
            Kind::OnPc => (&mut self.usage.on_pc_today, &mut self.usage.on_pc_total),
            Kind::Learned => (&mut self.usage.learned_today, &mut self.usage.learned_total),
        };
        *today += times;
        *total += times;
        if let Err(error) = serde_json::to_vec(&self.usage).map_err(anyhow::Error::from).and_then(|b| Ok(fs::write(&self.path, b)?)) {
            tracing::warn!("the usage count could not be saved: {error:#}");
        }
    }

    pub fn view(&mut self, day: &str) -> Usage {
        self.turn(day);
        self.usage.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_are_kept_and_the_day_starts_fresh() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("usage.json");
        let mut m = Meter::open(&path);
        m.count(Kind::Ai, 3, "2026-12-26");
        m.count(Kind::OnPc, 2, "2026-12-26");
        m.count(Kind::Learned, 1, "2026-12-26");
        m.count(Kind::Ai, 0, "2026-12-27");
        let mut again = Meter::open(&path);
        assert_eq!((again.view("2026-12-26").ai_today, again.view("2026-12-26").on_pc_today), (3, 2));
        again.count(Kind::Ai, 1, "2026-12-27");
        let now = Meter::open(&path).view("2026-12-27");
        assert_eq!((now.ai_today, now.ai_total, now.on_pc_today, now.on_pc_total, now.learned_total), (1, 4, 0, 2, 1));
    }
}
