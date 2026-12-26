use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};

use crate::nlu::text::tokenize;

const MOST: usize = 100;
const MOST_STEPS: usize = 12;
const LONGEST_NAME: usize = 6;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    pub steps: Vec<String>,
}

pub struct Routines {
    path: PathBuf,
    known: HashMap<String, Routine>,
}

pub fn key(said: &str) -> Option<String> {
    let words: Vec<String> = tokenize(said).into_iter().map(|t| t.key).collect();
    ((1..=LONGEST_NAME).contains(&words.len()) && !said.contains('?')).then(|| words.join(" "))
}

fn tidy(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Routines {
    pub fn open(path: &Path) -> Self {
        let known = fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        Self { path: path.to_path_buf(), known }
    }

    pub fn list(&self) -> Vec<Routine> {
        let mut all: Vec<Routine> = self.known.values().cloned().collect();
        all.sort_by_key(|r| r.name.to_lowercase());
        all
    }

    pub fn recall(&self, said: &str) -> Option<Routine> {
        self.known.get(&key(said)?).cloned()
    }

    pub fn save(&mut self, name: &str, steps: &[String]) -> Result<Routine> {
        let name = tidy(name);
        let key = key(&name);
        ensure!(name.chars().count() >= 3 && key.is_some(), "give the routine a short name of one to six words");
        let steps: Vec<String> = steps.iter().map(|s| tidy(s)).filter(|s| !s.is_empty()).collect();
        ensure!(!steps.is_empty(), "a routine needs at least one step");
        ensure!(steps.len() <= MOST_STEPS, "a routine can have at most {MOST_STEPS} steps");
        let key = key.unwrap_or_default();
        ensure!(self.known.len() < MOST || self.known.contains_key(&key), "there are too many routines; delete one first");
        let routine = Routine { name, steps };
        self.known.insert(key, routine.clone());
        self.store()?;
        Ok(routine)
    }

    pub fn delete(&mut self, name: &str) -> Result<bool> {
        let gone = key(name).is_some_and(|k| self.known.remove(&k).is_some());
        if gone {
            self.store()?;
        }
        Ok(gone)
    }

    fn store(&self) -> Result<()> {
        let draft = self.path.with_extension("json.new");
        fs::write(&draft, serde_json::to_vec_pretty(&self.known)?)?;
        fs::rename(&draft, &self.path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn routines_are_saved_found_by_what_is_said_and_deleted() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("routines.json");
        let mut r = Routines::open(&path);
        let steps = vec!["open  chrome".to_string(), " ".to_string(), "volume 30".to_string()];
        assert_eq!(r.save(" Work  mode ", &steps).unwrap().steps, ["open chrome", "volume 30"]);
        assert!(r.save("x", &steps).is_err());
        assert!(r.save("one two three four five six seven", &steps).is_err());
        assert!(r.save("night mode", &[]).is_err());
        assert!(r.save("night mode", &vec!["mute".to_string(); 13]).is_err());
        let again = Routines::open(&path);
        assert_eq!(again.recall("work mode!").map(|x| x.name), Some("Work mode".into()));
        assert_eq!(again.recall("work"), None);
        assert_eq!(again.list().len(), 1);
        assert!(r.delete("WORK MODE").unwrap());
        assert!(!r.delete("work mode").unwrap());
        assert!(Routines::open(&path).list().is_empty());
    }
}
