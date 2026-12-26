use std::path::{Path, PathBuf};
use std::sync::Once;

use anyhow::{Context, Result, ensure};
use parking_lot::Mutex;
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperState};

use super::capture::RATE;
use crate::nlu::text::tokenize;

pub struct Whisper {
    ctx: WhisperContext,
    state: Mutex<Option<WhisperState>>,
    threads: i32,
    taught: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ears {
    pub model: PathBuf,
    pub gpu: bool,
    pub wake: Option<PathBuf>,
}

const PROMPT: &str =
    "Nova, YouTube kholo. Volume badhao. Awaaz kam karo. Brightness kam karo. Gaana bajao. Gaana roko. Notepad band karo. Kitne baje hain?";
const HINT: &str = "Nova WhatsApp kya hai? Nova, what is Chrome? Nova YouTube kya hai? Nova, what is VS Code? \
Nova Notepad, desktop, screenshot, brightness, volume aur gaana kya hota hai?";
const INVENTED: &[&str] =
    &["Nova, what is your name", "Nova, what is it", "Nova, how are you", "Nova, what is this", "what is it", "what is your name"];
const SHORT_CONTEXT: i32 = 768;
const SHORT_SECONDS: usize = 14;

impl Whisper {
    pub fn load(model: &Path, gpu: bool) -> Result<Self> {
        static LOGS: Once = Once::new();
        LOGS.call_once(whisper_rs::install_logging_hooks);
        let mut params = WhisperContextParameters::default();
        params.use_gpu(gpu);
        params.flash_attn(gpu);
        let ctx = WhisperContext::new_with_params(model, params).context("cannot load speech model")?;
        let threads = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4)) as i32;
        let taught = model.file_name().is_some_and(|name| name.to_string_lossy().contains("hinglish"));
        Ok(Self { ctx, state: Mutex::default(), threads, taught })
    }

    pub fn warm(&self) {
        let faint: Vec<f32> = (0..RATE).map(|i| (i as f32 * 0.17).sin() * 0.002).collect();
        if let Err(e) = self.hear(&faint, self.taught.then_some(HINT)) {
            tracing::warn!(error = %format!("{e:#}"), "speech model could not be warmed up");
        }
    }

    pub fn transcribe(&self, audio: &[f32]) -> Result<Option<String>> {
        if !self.taught {
            return self.hear(audio, Some(PROMPT));
        }
        match self.hear(audio, Some(HINT))? {
            Some(text) if repeats_hint(&text) => self.hear(audio, None),
            heard => Ok(heard),
        }
    }

    fn hear(&self, audio: &[f32], hint: Option<&str>) -> Result<Option<String>> {
        let mut p = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
        p.set_n_threads(self.threads);
        p.set_language(Some(if self.taught { "en" } else { "hi" }));
        if let Some(hint) = hint {
            p.set_initial_prompt(hint);
        }
        p.set_no_timestamps(self.taught);
        p.set_no_context(true);
        p.set_single_segment(true);
        p.set_suppress_blank(true);
        p.set_suppress_nst(true);
        p.set_print_progress(false);
        p.set_print_realtime(false);
        p.set_print_special(false);
        p.set_print_timestamps(false);
        ensure!(!audio.is_empty(), "nothing was recorded");
        let mut padded = audio.to_vec();
        padded.resize(audio.len().max(RATE + RATE / 10), 0.0);

        if !self.taught && padded.len() <= SHORT_SECONDS * RATE {
            p.set_audio_ctx(SHORT_CONTEXT);
        }

        let mut kept = self.state.lock();
        let mut state = match kept.take() {
            Some(state) => state,
            None => self.ctx.create_state().context("speech recogniser out of memory")?,
        };
        state.full(p, &padded).context("speech recognition failed")?;
        let mut text = String::new();
        for s in state.as_iter() {
            if s.no_speech_probability() < 0.6 {
                text.push_str(&s.to_str_lossy()?);
            }
        }
        *kept = Some(state);
        let text = text.trim();
        Ok((!is_hallucination(text)).then(|| text.to_string()))
    }
}

fn repeats_hint(text: &str) -> bool {
    let plain = |text: &str| tokenize(text).into_iter().map(|t| t.key).collect::<Vec<_>>();
    let heard = plain(text);
    heard.len() > 1 && HINT.split('?').chain(INVENTED.iter().copied()).map(plain).any(|said| said == heard)
}

fn is_hallucination(text: &str) -> bool {
    let t = text.to_lowercase();
    if t.trim_matches(|c: char| !c.is_alphanumeric()) == "nan" {
        return true;
    }
    if t.is_empty() || PROMPT.contains(text) && text.split_whitespace().count() > 3 {
        return true;
    }
    const PHRASES: &[&str] =
        &["subtitle", "thank you for watching", "thanks for watching", "subscribe", "सब्सक्राइब", "amara.org", "[music", "(music"];
    if PHRASES.iter().any(|p| t.contains(p)) {
        return true;
    }
    let words: Vec<&str> = t.split_whitespace().collect();
    let distinct = words.iter().collect::<std::collections::HashSet<_>>().len();
    words.len() >= 6 && distinct * 3 <= words.len()
}

#[cfg(test)]
mod tests {
    use super::{is_hallucination, repeats_hint};

    #[test]
    fn filters_invented_text() {
        assert!(is_hallucination(""));
        assert!(is_hallucination("Thanks for watching!"));
        assert!(is_hallucination("हाँ हाँ हाँ हाँ हाँ हाँ हाँ"));
        assert!(!is_hallucination("क्रोम खोलो"));
        assert!(!is_hallucination("जार्विस, क्रोम खोलो"));
    }

    #[test]
    fn notices_its_own_hint() {
        assert!(repeats_hint("Nova, what is Chrome?"));
        assert!(repeats_hint("Nova, what is your name?"));
        assert!(!repeats_hint("Nova, open Chrome."));
        assert!(!repeats_hint("Nova"));
    }
}
