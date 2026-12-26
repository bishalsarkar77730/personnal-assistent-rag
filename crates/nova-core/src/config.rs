use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

use crate::guard::Guardrails;
use crate::lang::ReplyIn;
use crate::persona::Gender;

#[derive(Debug, Clone)]
pub struct Paths {
    root: PathBuf,
}

impl Paths {
    pub fn new(root: impl Into<PathBuf>) -> Result<Self> {
        let paths = Self { root: root.into() };
        for dir in [paths.root.clone(), paths.knowledge(), paths.models(), paths.logs()] {
            fs::create_dir_all(&dir).with_context(|| format!("cannot create {}", dir.display()))?;
        }
        Ok(paths)
    }
    pub fn knowledge(&self) -> PathBuf {
        self.root.join("knowledge")
    }
    pub fn models(&self) -> PathBuf {
        self.root.join("models")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn browser(&self) -> PathBuf {
        self.root.join("browser")
    }
    pub fn index_db(&self) -> PathBuf {
        self.root.join("index.db")
    }
    pub fn settings(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn routines(&self) -> PathBuf {
        self.root.join("routines.json")
    }
    pub fn usage(&self) -> PathBuf {
        self.root.join("usage.json")
    }
    pub fn routes(&self) -> PathBuf {
        self.root.join("routes.json")
    }
    pub fn habits(&self) -> PathBuf {
        self.root.join("habits.json")
    }
    pub fn router(&self) -> PathBuf {
        self.root.join("router.json")
    }
    pub fn voiceprint(&self) -> PathBuf {
        self.root.join("voiceprint.json")
    }
    pub fn root(&self) -> &Path {
        &self.root
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpeechModel {
    Base,
    Small,
    Large,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceFrom {
    #[default]
    Pc,
    Internet,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub gemini_model: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub prefer_local: bool,
    pub voice_output: bool,
    pub voice_gender: Gender,
    pub voice_input: bool,
    pub only_my_voice: bool,
    pub speech_model: SpeechModel,
    pub voice_from: VoiceFrom,
    pub reply_in: ReplyIn,
    pub web_search: bool,
    pub city: String,
    pub start_with_windows: bool,
    pub pause_while_gaming: bool,
    pub hotkey_enabled: bool,
    pub screen_control: bool,
    pub browser: String,
    pub phone_access: bool,
    pub screen_view: bool,
    pub floating_core: bool,
    pub notices: bool,
    pub guardrails: Guardrails,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            gemini_model: "gemini-3.5-flash".into(),
            ollama_url: "http://127.0.0.1:11434".into(),
            ollama_model: "qwen2.5:7b".into(),
            prefer_local: false,
            voice_output: true,
            voice_gender: Gender::Male,
            voice_input: false,
            only_my_voice: false,
            speech_model: SpeechModel::Base,
            voice_from: VoiceFrom::Pc,
            reply_in: ReplyIn::Auto,
            web_search: true,
            city: String::new(),
            start_with_windows: false,
            pause_while_gaming: true,
            hotkey_enabled: true,
            screen_control: false,
            browser: String::new(),
            phone_access: false,
            screen_view: false,
            floating_core: true,
            notices: true,
            guardrails: Guardrails::default(),
        }
    }
}

impl Settings {
    pub fn load(path: &Path) -> Self {
        let mut settings: Self = load_json(path).unwrap_or_default();
        settings.guardrails.tidy();
        settings
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        save_json(path, self)
    }

    pub fn validate(&self) -> Result<()> {
        let url = url::Url::parse(&self.ollama_url).context("Ollama URL is not valid")?;
        anyhow::ensure!(matches!(url.scheme(), "http" | "https"), "Ollama URL must be http or https");
        let model_ok = |m: &str| !m.is_empty() && m.len() < 100 && m.chars().all(|c| c.is_ascii_alphanumeric() || "-._:/".contains(c));
        anyhow::ensure!(model_ok(&self.gemini_model) && !self.gemini_model.contains(['/', ':']), "Gemini model name is not valid");
        anyhow::ensure!(model_ok(&self.ollama_model), "Ollama model name is not valid");
        anyhow::ensure!(self.city.chars().count() <= 80, "City name is too long");
        anyhow::ensure!(self.browser.chars().count() <= 200, "Browser name is too long");
        self.guardrails.validate()?;
        Ok(())
    }
}

pub fn load_json<T: for<'a> Deserialize<'a>>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    match serde_json::from_slice(&bytes) {
        Ok(v) => Some(v),
        Err(e) => {
            tracing::warn!(file = %path.display(), error = %e, "unreadable file set aside");
            let _ = fs::rename(path, path.with_extension("corrupt"));
            None
        }
    }
}

pub fn save_json<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let tmp = path.with_extension("tmp");
    let mut f = fs::File::create(&tmp).with_context(|| format!("cannot write {}", tmp.display()))?;
    f.write_all(&serde_json::to_vec_pretty(value)?)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path).with_context(|| format!("cannot replace {}", path.display()))
}

pub mod secret {
    use anyhow::Result;

    use crate::vault::{self, GEMINI};

    pub fn load() -> Option<String> {
        let kept = vault::load(GEMINI).unwrap_or_else(|e| {
            tracing::warn!(error = %e, "cannot read API key");
            None
        });
        kept.or_else(|| std::env::var("GEMINI_API_KEY").ok()).filter(|k| !k.trim().is_empty())
    }

    pub fn store(key: &str) -> Result<()> {
        vault::store(GEMINI, key)
    }

    pub fn delete() -> Result<()> {
        vault::delete(GEMINI)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corrupt_settings_fall_back_to_defaults_and_are_kept() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        fs::write(&p, "{ not json").unwrap();
        assert_eq!(Settings::load(&p), Settings::default());
        assert!(p.with_extension("corrupt").exists());
    }

    #[test]
    fn settings_round_trip_and_tolerate_missing_fields() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("settings.json");
        let s = Settings { voice_input: true, ..Default::default() };
        s.save(&p).unwrap();
        assert_eq!(Settings::load(&p), s);
        fs::write(&p, r#"{"web_search": false}"#).unwrap();
        assert!(!Settings::load(&p).web_search);
    }

    #[test]
    fn rejects_bad_settings() {
        let bad = |f: fn(&mut Settings)| {
            let mut s = Settings::default();
            f(&mut s);
            s.validate().is_err()
        };
        assert!(bad(|s| s.ollama_url = "file:///c:/x".into()));
        assert!(bad(|s| s.gemini_model = "../../x".into()));
        assert!(Settings::default().validate().is_ok());
    }
}
