use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, LazyLock};

use anyhow::{Result, ensure};
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};

use crate::nlu::apps::{App, AppIndex};
use crate::nlu::text::fold;

const MOST_ENTRIES: usize = 100;
const LONGEST_ENTRY: usize = 260;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rule {
    Allow,
    Ask,
    Block,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Guardrails {
    pub power: Rule,
    pub close: Rule,
    pub send: Rule,
    pub delete: Rule,
    pub install: Rule,
    pub command: Rule,
    pub buy: Rule,
    pub account: Rule,
    pub apps: Vec<String>,
    pub folders: Vec<String>,
}

impl Default for Guardrails {
    fn default() -> Self {
        Self {
            power: Rule::Ask,
            close: Rule::Allow,
            send: Rule::Ask,
            delete: Rule::Ask,
            install: Rule::Ask,
            command: Rule::Ask,
            buy: Rule::Ask,
            account: Rule::Ask,
            apps: Vec::new(),
            folders: Vec::new(),
        }
    }
}

impl Guardrails {
    pub fn tidy(&mut self) {
        for list in [&mut self.apps, &mut self.folders] {
            let mut seen = Vec::new();
            list.retain_mut(|entry| {
                *entry = entry.trim().to_string();
                let key = entry.to_lowercase();
                let new = !entry.is_empty() && !seen.contains(&key);
                seen.push(key);
                new
            });
        }
        for rule in [&mut self.install, &mut self.command, &mut self.buy, &mut self.account] {
            if *rule == Rule::Allow {
                *rule = Rule::Ask;
            }
        }
    }

    pub fn validate(&self) -> Result<()> {
        for list in [&self.apps, &self.folders] {
            ensure!(list.len() <= MOST_ENTRIES, "The list is too long");
            ensure!(list.iter().all(|e| e.chars().count() <= LONGEST_ENTRY), "An entry in the list is too long");
        }
        ensure!(self.apps.iter().all(|a| !fold(a).is_empty()), "An app name needs letters or numbers");
        ensure!(self.folders.iter().all(|f| Path::new(f).is_absolute()), "Give the whole path of a folder, such as D:\\Private");
        Ok(())
    }
}

#[derive(Debug, Default)]
pub struct Fence {
    names: Vec<String>,
    programs: Vec<String>,
    folders: Vec<PathBuf>,
}

fn stem(program: &str) -> String {
    let lower = program.to_lowercase();
    lower.strip_suffix(".exe").map_or(lower.clone(), str::to_string)
}

fn parts(path: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            Component::RootDir => {}
            other => {
                let text = other.as_os_str().to_string_lossy().to_lowercase();
                out.push(text.trim_start_matches(r"\\?\").trim_end_matches(['.', ' ']).to_string());
            }
        }
    }
    out
}

impl Fence {
    pub fn new(rules: &Guardrails) -> Self {
        let known = AppIndex::default();
        let names: Vec<String> = rules.apps.iter().map(|a| fold(a)).filter(|key| !key.is_empty()).collect();
        let resolved: Vec<&App> = names.iter().filter_map(|key| known.exact(key)).collect();
        let mut programs: Vec<String> = resolved.iter().filter_map(|a| a.process).map(stem).collect();
        programs.extend(rules.apps.iter().map(|a| stem(a.trim())));
        let mut names = names;
        names.extend(resolved.iter().map(|a| fold(&a.id)));
        Self { names, programs, folders: rules.folders.iter().map(PathBuf::from).collect() }
    }

    pub fn app(&self, app: &App) -> bool {
        self.names.contains(&fold(&app.id)) || app.process.is_some_and(|p| self.programs.contains(&stem(p)))
    }

    pub fn window(&self, program: &str, title: &str) -> bool {
        if self.names.is_empty() && self.folders.is_empty() {
            return false;
        }
        let program = stem(program);
        if self.programs.contains(&program) || self.names.contains(&fold(&program)) {
            return true;
        }
        let plain = title.replace(['–', '—', '|'], "-");
        let pieces: Vec<&str> = plain.split(" - ").collect();
        if pieces.iter().any(|piece| self.names.contains(&fold(piece))) {
            return true;
        }
        program == "explorer"
            && self.folders.iter().any(|folder| {
                let shown = title.trim();
                pieces.iter().chain([&shown]).any(|piece| {
                    let there = Path::new(piece.trim());
                    folder.file_name().is_some_and(|n| n.eq_ignore_ascii_case(there.as_os_str())) || there.is_absolute() && self.path(there)
                })
            })
    }

    pub fn path(&self, path: &Path) -> bool {
        if self.folders.is_empty() {
            return false;
        }
        let inside = parts(path);
        self.folders.iter().any(|folder| inside.starts_with(&parts(folder)))
    }
}

static CURRENT: LazyLock<RwLock<Arc<Fence>>> = LazyLock::new(RwLock::default);

pub fn set(rules: &Guardrails) {
    *CURRENT.write() = Arc::new(Fence::new(rules));
}

pub fn current() -> Arc<Fence> {
    CURRENT.read().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fence(apps: &[&str], folders: &[&str]) -> Fence {
        let list = |items: &[&str]| items.iter().map(|s| s.to_string()).collect();
        Fence::new(&Guardrails { apps: list(apps), folders: list(folders), ..Guardrails::default() })
    }

    #[test]
    fn blocked_apps_are_recognised_by_program_and_title() {
        let f = fence(&["WhatsApp", "MS Word", "Gmail"], &[]);
        assert!(f.window("WhatsApp.exe", "Chat with someone"));
        assert!(f.window("winword.exe", "Letter.docx"));
        assert!(f.window("chrome.exe", "Inbox (3) - someone - Gmail - Google Chrome"));
        assert!(f.window("ApplicationFrameHost.exe", "WhatsApp"));
        assert!(!f.window("chrome.exe", "How to leave WhatsApp groups - Google Chrome"));
        assert!(!f.window("notepad.exe", "words.txt - Notepad"));
        let index = AppIndex::default();
        assert!(f.app(index.resolve(&["vord"]).or(index.resolve(&["word"])).unwrap()));
        assert!(!f.app(index.resolve(&["notepad"]).unwrap()));
    }

    #[test]
    fn blocked_folders_include_what_is_inside() {
        let f = fence(&[], &[r"D:\Private", r"C:\Users\me\Bank papers\"]);
        for inside in
            [r"D:\Private", r"d:\private\a\b.pdf", r"D:\x\..\Private\c.txt", r"C:\users\ME\bank papers\x.pdf", r"\\?\D:\Private\a"]
        {
            assert!(f.path(Path::new(inside)), "{inside}");
        }
        for outside in [r"D:\Private2\a.pdf", r"D:\", r"C:\Users\me\Documents", r"D:\Private\..\Open\a.txt"] {
            assert!(!f.path(Path::new(outside)), "{outside}");
        }
        assert!(f.window("explorer.exe", "Private - File Explorer"));
        assert!(f.window("explorer.exe", r"D:\Private\taxes"));
        assert!(!f.window("explorer.exe", "Downloads - File Explorer"));
    }

    #[test]
    fn nothing_is_blocked_by_default() {
        let f = Fence::new(&Guardrails::default());
        assert!(!f.window("chrome.exe", "Gmail") && !f.path(Path::new(r"C:\")));
    }

    #[test]
    fn dangerous_kinds_cannot_be_left_unasked() {
        let mut rules: Guardrails = serde_json::from_str(r#"{"buy":"allow","send":"allow","apps":[" Signal ","signal",""]}"#).unwrap();
        rules.tidy();
        assert_eq!((rules.buy, rules.send, rules.power), (Rule::Ask, Rule::Allow, Rule::Ask));
        assert_eq!(rules.apps, ["Signal"]);
        assert!(rules.validate().is_ok());
        assert!(Guardrails { folders: vec!["Private".into()], ..rules }.validate().is_err());
    }
}
