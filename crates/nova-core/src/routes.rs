use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::habits;

const MOST: usize = 200;
const MOST_STEPS: usize = 30;
const LONGEST: usize = 24;
const ALIKE: f32 = 0.5;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Spot {
    pub role: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Move {
    Click { spot: Spot, right: bool, count: u8 },
    Type { text: String, into: Option<Spot>, replace: bool },
    Keys(String),
    Scroll { on: Option<Spot>, amount: i32 },
    Focus(String),
    Wait(f64),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub app: String,
    pub focus: Option<Spot>,
    pub act: Move,
    pub step: String,
    pub hint: String,
    pub risky: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub task: String,
    pub steps: Vec<Step>,
    pub ends_in: String,
    #[serde(default)]
    used: u64,
}

impl Route {
    pub fn new(task: &str, steps: Vec<Step>, ends_in: &str) -> Option<Self> {
        let fits = !steps.is_empty() && steps.len() <= MOST_STEPS;
        fits.then(|| Self { task: task.to_string(), steps, ends_in: ends_in.to_string(), used: 0 })
    }

    pub fn lines(&self) -> Vec<String> {
        let at = |spot: &Spot| format!("{} \"{}\"", spot.role, spot.name);
        self.steps
            .iter()
            .map(|s| {
                let deed = match &s.act {
                    Move::Click { spot, right, count } => {
                        let kind = if *right {
                            "right-click"
                        } else if *count > 1 {
                            "double-click"
                        } else {
                            "click"
                        };
                        format!("{kind} {}", at(spot))
                    }
                    Move::Type { text, into: Some(spot), .. } => format!("type \"{text}\" into {}", at(spot)),
                    Move::Type { text, into: None, .. } => format!("type \"{text}\""),
                    Move::Keys(keys) => format!("press {keys}"),
                    Move::Scroll { on: Some(spot), amount } => format!("scroll {amount} on {}", at(spot)),
                    Move::Scroll { on: None, amount } => format!("scroll {amount}"),
                    Move::Focus(title) => format!("switch to window \"{title}\""),
                    Move::Wait(seconds) => format!("wait {seconds} s"),
                };
                format!("in {}: {deed}", s.app)
            })
            .collect()
    }
}

pub struct Routes {
    path: PathBuf,
    known: HashMap<String, Route>,
    clock: u64,
}

pub fn key(said: &str) -> Option<String> {
    habits::key_within(said, LONGEST)
}

impl Routes {
    pub fn open(path: &Path) -> Self {
        let known: HashMap<String, Route> = fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let clock = known.values().map(|r| r.used).max().unwrap_or(0);
        Self { path: path.to_path_buf(), known, clock }
    }

    pub fn len(&self) -> usize {
        self.known.len()
    }

    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    pub fn list(&self) -> Vec<(String, Route)> {
        let mut all: Vec<(String, Route)> = self.known.iter().map(|(k, r)| (k.clone(), r.clone())).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    pub fn recall(&mut self, said: &str) -> Option<Route> {
        let key = key(said)?;
        self.clock += 1;
        let route = self.known.get_mut(&key)?;
        route.used = self.clock;
        Some(route.clone())
    }

    pub fn alike(&self, said: &str) -> Option<Route> {
        let key = key(said)?;
        let words: HashSet<&str> = key.split(' ').collect();
        let score = |other: &str| {
            let theirs: HashSet<&str> = other.split(' ').collect();
            words.intersection(&theirs).count() as f32 / words.union(&theirs).count() as f32
        };
        self.known
            .iter()
            .map(|(k, route)| (score(k), route))
            .filter(|(score, _)| *score >= ALIKE)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, route)| route.clone())
    }

    pub fn learn(&mut self, said: &str, mut route: Route) -> bool {
        let Some(key) = key(said) else { return false };
        self.clock += 1;
        route.used = self.clock;
        self.known.insert(key, route);
        if self.known.len() > MOST
            && let Some(oldest) = self.known.iter().min_by_key(|(_, r)| r.used).map(|(k, _)| k.clone())
        {
            self.known.remove(&oldest);
        }
        self.save();
        true
    }

    pub fn unlearn(&mut self, said: &str) -> bool {
        let gone = key(said).is_some_and(|k| self.known.remove(&k).is_some());
        if gone {
            self.save();
        }
        gone
    }

    fn save(&self) {
        let written = serde_json::to_vec_pretty(&self.known).map_err(anyhow::Error::from).and_then(|bytes| {
            let draft = self.path.with_extension("json.new");
            fs::write(&draft, bytes)?;
            fs::rename(&draft, &self.path)?;
            Ok(())
        });
        if let Err(error) = written {
            tracing::warn!("a learned screen task could not be saved: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn route(task: &str) -> Route {
        let spot = Spot { role: "Button".into(), name: "Save".into() };
        let steps = vec![
            Step {
                app: "x.exe".into(),
                focus: None,
                act: Move::Keys("win".into()),
                step: String::new(),
                hint: String::new(),
                risky: false,
            },
            Step {
                app: "notepad.exe".into(),
                focus: None,
                act: Move::Click { spot, right: false, count: 1 },
                step: String::new(),
                hint: String::new(),
                risky: false,
            },
        ];
        Route::new(task, steps, "notepad.exe").unwrap()
    }

    #[test]
    fn a_screen_task_is_kept_found_again_and_dropped() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("routes.json");
        let mut r = Routes::open(&path);
        assert!(r.learn("Notepad mein naya note banao", route("make a note")));
        assert!(!r.learn("isko save karo", route("x")));
        assert!(!r.learn("what is on my screen?", route("x")));
        assert_eq!(Routes::open(&path).recall("notepad mein naya note banao!").map(|x| x.task), Some("make a note".into()));
        assert_eq!(r.alike("notepad mein naya bada note banao").map(|x| x.task), Some("make a note".into()));
        assert_eq!(r.alike("chrome mein gmail kholo"), None);
        assert_eq!(route("t").lines(), ["in x.exe: press win", "in notepad.exe: click Button \"Save\""]);
        assert!(r.unlearn("notepad mein naya note banao"));
        assert!(Routes::open(&path).is_empty());
        assert!(Route::new("t", Vec::new(), "x").is_none());
    }
}
