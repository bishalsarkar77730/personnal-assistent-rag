use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::nlu::text::tokenize;

const TOOLS: [&str; 4] = ["open_app", "play_music", "media_control", "set_volume"];
const MOST: usize = 400;
const TRUSTED_AFTER: u32 = 2;
const VAGUE: &str =
    "it that this these those again same more another one other woh wo wahi vahi yeh ye isko isse usko use phir fir dobara aur";
const DENIALS: &str = "no nope nahi nahin galat wrong not";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Habit {
    pub tool: String,
    pub args: Value,
    seen: u32,
    used: u64,
}

pub struct Habits {
    path: PathBuf,
    known: HashMap<String, Habit>,
    clock: u64,
}

pub fn key(said: &str) -> Option<String> {
    key_within(said, 12)
}

pub fn key_within(said: &str, longest: usize) -> Option<String> {
    let words: Vec<String> = tokenize(said).into_iter().map(|t| t.key).collect();
    let vague: Vec<String> = tokenize(VAGUE).into_iter().map(|t| t.key).collect();
    let plain = (2..=longest).contains(&words.len()) && !said.contains('?') && !words.iter().any(|w| vague.contains(w));
    plain.then(|| words.join(" "))
}

pub fn denies(said: &str) -> bool {
    let denials: Vec<String> = tokenize(DENIALS).into_iter().map(|t| t.key).collect();
    tokenize(said).first().is_some_and(|t| denials.contains(&t.key))
}

impl Habits {
    pub fn open(path: &Path) -> Self {
        let known: HashMap<String, Habit> = fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let clock = known.values().map(|h| h.used).max().unwrap_or(0);
        Self { path: path.to_path_buf(), known, clock }
    }

    pub fn len(&self) -> usize {
        self.known.values().filter(|h| h.seen >= TRUSTED_AFTER).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn list(&self) -> Vec<(String, Habit, bool)> {
        let mut all: Vec<(String, Habit, bool)> = self.known.iter().map(|(k, h)| (k.clone(), h.clone(), h.seen >= TRUSTED_AFTER)).collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        all
    }

    pub fn recall(&mut self, said: &str) -> Option<Habit> {
        let key = key(said)?;
        self.clock += 1;
        let habit = self.known.get_mut(&key).filter(|h| h.seen >= TRUSTED_AFTER)?;
        habit.used = self.clock;
        Some(habit.clone())
    }

    pub fn learn(&mut self, said: &str, tool: &str, args: &Value) -> bool {
        let Some(key) = key(said) else { return false };
        if !TOOLS.contains(&tool) {
            return false;
        }
        self.clock += 1;
        let clock = self.clock;
        let habit = self.known.entry(key).or_insert_with(|| Habit { tool: tool.into(), args: args.clone(), seen: 0, used: clock });
        if habit.tool == tool && habit.args == *args {
            habit.seen += 1;
        } else {
            *habit = Habit { tool: tool.into(), args: args.clone(), seen: 1, used: clock };
        }
        habit.used = clock;
        if self.known.len() > MOST
            && let Some(oldest) = self.known.iter().min_by_key(|(_, h)| h.used).map(|(k, _)| k.clone())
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
            tracing::warn!("what was learned could not be saved: {error:#}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_phrase_becomes_a_habit_only_after_it_meant_the_same_twice() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("habits.json");
        let mut h = Habits::open(&path);
        let song = json!({"query": "Kesariya"});
        assert!(h.learn("mera favourite gaana lagao", "play_music", &song));
        assert_eq!(h.recall("mera favourite gaana lagao"), None);
        assert!(h.learn("Mera favourite gaana lagao!", "play_music", &song));
        assert_eq!(h.recall("mera favourite gaana lagao").map(|x| (x.tool, x.args)), Some(("play_music".to_string(), song.clone())));
        assert_eq!(Habits::open(&path).len(), 1);

        assert!(h.learn("mera favourite gaana lagao", "play_music", &json!({"query": "Tum Hi Ho"})));
        assert_eq!(h.recall("mera favourite gaana lagao"), None);

        h.learn("start my work setup", "open_app", &json!({"name": "vscode"}));
        h.learn("start my work setup", "open_app", &json!({"name": "vscode"}));
        assert!(h.recall("start my work setup").is_some());
        assert!(h.unlearn("start my work setup"));
        assert_eq!(Habits::open(&path).recall("start my work setup"), None);
    }

    #[test]
    fn unsafe_or_unclear_phrases_are_never_learned() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = Habits::open(&dir.path().join("habits.json"));
        let args = json!({"name": "chrome"});
        assert!(!h.learn("open it again", "open_app", &args));
        assert!(!h.learn("haan", "open_app", &args));
        assert!(!h.learn("which browser do I have?", "open_app", &args));
        assert!(!h.learn("clean up my downloads folder", "use_computer", &json!({"task": "x"})));
        assert!(!h.learn("yaad rakho mera naam", "remember", &json!({"fact": "x"})));
        assert!(h.is_empty());
        assert!(denies("No, not that one") && denies("nahi yaar") && denies("galat hai") && !denies("open notepad"));
    }

    #[test]
    fn the_least_used_habits_make_room_for_new_ones() {
        let dir = tempfile::tempdir().unwrap();
        let mut h = Habits::open(&dir.path().join("habits.json"));
        for n in 0..MOST + 5 {
            h.learn(&format!("open thing number{n}"), "open_app", &json!({"name": "x"}));
        }
        assert_eq!(h.known.len(), MOST);
        let held = |n: usize| h.known.contains_key(&key(&format!("open thing number{n}")).unwrap());
        assert!(!held(0) && !held(4) && held(5) && held(MOST + 4));
    }
}
