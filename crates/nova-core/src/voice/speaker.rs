use std::io::Cursor;
use std::num::NonZero;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail, ensure};
use msedge_tts::tts::SpeechConfig;
use parking_lot::Mutex;
use rodio::Source;

use super::local::LocalVoice;
use crate::nlu::text::{is_devanagari, transliterate};
use crate::persona::{self, Gender};

pub struct Speaker {
    tx: Sender<Job>,
    generation: Arc<AtomicU64>,
}

enum Job {
    Warm,
    Part { id: u64, text: String, hindi: bool },
    End(u64),
}

enum Clip {
    Sound(u64, Sound),
    End(u64),
}

pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
    pub channels: u16,
}

#[derive(Default)]
struct Local {
    dir: Option<PathBuf>,
    paused: bool,
    loaded: Option<(LocalVoice, Instant)>,
}

static LOCAL: Mutex<Local> = Mutex::new(Local { dir: None, paused: false, loaded: None });

pub fn use_local(dir: Option<PathBuf>) {
    let mut local = LOCAL.lock();
    if local.dir != dir {
        *local = Local { dir, paused: local.paused, loaded: None };
    }
}

pub fn pause_local(on: bool) {
    let mut local = LOCAL.lock();
    local.paused = on;
    if on {
        local.loaded = None;
    }
}

pub fn unload_local_after(idle: Duration) {
    if let Some(mut local) = LOCAL.try_lock()
        && local.loaded.as_ref().is_some_and(|(_, used)| used.elapsed() > idle)
    {
        local.loaded = None;
    }
}

fn with_local<T>(act: impl FnOnce(&mut LocalVoice) -> Result<T>) -> Option<Result<T>> {
    let mut local = LOCAL.lock();
    if local.paused {
        return None;
    }
    let dir = local.dir.clone()?;
    if local.loaded.is_none() {
        let started = Instant::now();
        match LocalVoice::load(&dir) {
            Ok(voice) => local.loaded = Some((voice, Instant::now())),
            Err(e) => {
                local.dir = None;
                return Some(Err(e));
            }
        }
        tracing::info!(ms = started.elapsed().as_millis() as u64, "offline voice loaded");
    }
    let (voice, used) = local.loaded.as_mut()?;
    *used = Instant::now();
    Some(act(voice))
}

const PATIENCE: Duration = Duration::from_secs(4);
const PATIENCE_PER_CHAR: Duration = Duration::from_millis(7);
const PATIENCE_WHILE_DOWN: Duration = Duration::from_millis(2500);
const DOWN_FOR: Duration = Duration::from_secs(120);
const NEXT_ASK: Duration = Duration::from_millis(1300);
const MOST_ASKS: usize = 3;
const MOST_WAITING: usize = 9;
const EMPTY_WAV: usize = 1000;
const MAX_CHARS: usize = 900;
static FAILED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static WAITING: AtomicUsize = AtomicUsize::new(0);

const LEVEL_STEP: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    Talking(bool),
    Level(u8),
}

impl Speaker {
    pub fn spawn(notify: impl Fn(Output) + Send + 'static) -> Result<Self> {
        let (tx, jobs) = channel::<Job>();
        let (ready, clips) = sync_channel::<Clip>(2);
        let generation = Arc::new(AtomicU64::new(0));
        let current = generation.clone();
        std::thread::Builder::new()
            .name("voice-maker".into())
            .spawn(move || make(&jobs, &ready, &current))
            .context("cannot start speech thread")?;
        let current = generation.clone();
        std::thread::Builder::new()
            .name("voice-output".into())
            .spawn(move || play(&clips, &current, &notify))
            .context("cannot start speech thread")?;
        Ok(Self { tx, generation })
    }

    pub fn warm(&self) {
        let _ = self.tx.send(Job::Warm);
    }

    pub fn begin(&self) -> u64 {
        self.generation.fetch_add(1, Ordering::SeqCst) + 1
    }

    pub fn part(&self, id: u64, text: &str, hindi: bool) {
        let _ = self.tx.send(Job::Part { id, text: text.to_string(), hindi });
    }

    pub fn end(&self, id: u64) {
        let _ = self.tx.send(Job::End(id));
    }

    pub fn stop(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
    }
}

fn make(jobs: &Receiver<Job>, ready: &SyncSender<Clip>, current: &AtomicU64) {
    while let Ok(job) = jobs.recv() {
        let clip = match job {
            Job::Warm => {
                if let Some(Err(e)) = with_local(|_| Ok(())) {
                    tracing::warn!(error = %format!("{e:#}"), "offline voice unavailable");
                }
                continue;
            }
            Job::Part { id, .. } if current.load(Ordering::SeqCst) != id => continue,
            Job::Part { id, text, hindi } => {
                let text = speakable(&text);
                if text.is_empty() {
                    continue;
                }
                match synthesize(&text, hindi, persona::current()) {
                    Ok(sound) => Clip::Sound(id, sound),
                    Err(e) => {
                        tracing::warn!(error = %format!("{e:#}"), "speech output failed");
                        continue;
                    }
                }
            }
            Job::End(id) => Clip::End(id),
        };
        if ready.send(clip).is_err() {
            return;
        }
    }
}

struct Playing {
    id: u64,
    player: rodio::Player,
    _sink: rodio::MixerDeviceSink,
}

fn open_player(id: u64) -> Result<Playing> {
    let sink = rodio::DeviceSinkBuilder::open_default_sink().context("no audio output")?;
    let player = rodio::Player::connect_new(sink.mixer());
    Ok(Playing { id, player, _sink: sink })
}

fn play(clips: &Receiver<Clip>, current: &AtomicU64, notify: &dyn Fn(Output)) {
    let mut playing: Option<Playing> = None;
    loop {
        let clip =
            if playing.is_some() { clips.recv_timeout(LEVEL_STEP) } else { clips.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        if let Some(over) = playing.take_if(|p| current.load(Ordering::SeqCst) != p.id) {
            over.player.stop();
            notify(Output::Talking(false));
        }
        match clip {
            Ok(Clip::Sound(id, sound)) if current.load(Ordering::SeqCst) == id => {
                if playing.is_none() {
                    match open_player(id) {
                        Ok(opened) => playing = Some(opened),
                        Err(e) => tracing::warn!(error = %format!("{e:#}"), "speech output failed"),
                    }
                }
                if let Some(playing) = &playing {
                    notify(Output::Talking(true));
                    sound_out(sound, &playing.player, &|| current.load(Ordering::SeqCst) != id, notify);
                }
            }
            Ok(Clip::End(id)) if current.load(Ordering::SeqCst) == id => {
                playing = None;
                notify(Output::Talking(false));
            }
            Ok(_) | Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn sound_out(sound: Sound, player: &rodio::Player, cancelled: &dyn Fn() -> bool, notify: &dyn Fn(Output)) {
    let (Some(channels), Some(rate)) = (NonZero::new(sound.channels), NonZero::new(sound.rate)) else { return };
    let levels = envelope(&sound.samples, usize::from(sound.channels) * sound.rate as usize / 20);
    player.append(rodio::buffer::SamplesBuffer::new(channels, rate, sound.samples));
    let started = Instant::now();
    while !player.empty() && !cancelled() {
        let at = (started.elapsed().as_millis() / LEVEL_STEP.as_millis()) as usize;
        notify(Output::Level(levels.get(at).copied().unwrap_or(0)));
        std::thread::sleep(LEVEL_STEP);
    }
}

fn decode(audio: Vec<u8>) -> Result<Sound> {
    let decoder = rodio::Decoder::new(Cursor::new(audio)).context("cannot decode speech")?;
    let (channels, rate) = (decoder.channels().get(), decoder.sample_rate().get());
    Ok(Sound { samples: decoder.collect(), rate, channels })
}

fn envelope(samples: &[f32], window: usize) -> Vec<u8> {
    samples.chunks(window.max(1)).map(super::loudness).collect()
}

pub fn synthesize(text: &str, hindi: bool, gender: Gender) -> Result<Sound> {
    let hindi = hindi || text.chars().any(is_devanagari);
    let started = Instant::now();
    match with_local(|voice| voice.say(text, hindi, gender)) {
        Some(Ok(sound)) => {
            tracing::debug!(ms = started.elapsed().as_millis() as u64, "spoken offline");
            return Ok(sound);
        }
        Some(Err(e)) => tracing::warn!(error = %format!("{e:#}"), "offline voice unavailable"),
        None => {}
    }
    decode(through_services(text, hindi, gender)?)
}

fn through_services(text: &str, hindi: bool, gender: Gender) -> Result<Vec<u8>> {
    let trouble = FAILED_AT.lock().is_some_and(|at| at.elapsed() < DOWN_FOR);
    match online(text, hindi, gender, patience(text, trouble)) {
        Ok(audio) => {
            *FAILED_AT.lock() = None;
            Ok(audio)
        }
        Err(e) => {
            *FAILED_AT.lock() = Some(Instant::now());
            tracing::warn!(error = %format!("{e:#}"), "online voice unavailable, using the Windows voice");
            offline(text, hindi, gender)
        }
    }
}

fn patience(text: &str, trouble: bool) -> Duration {
    let normal = PATIENCE + PATIENCE_PER_CHAR * text.chars().count() as u32;
    if trouble { normal.min(PATIENCE_WHILE_DOWN) } else { normal }
}

struct Slot;

impl Slot {
    fn take() -> Option<Self> {
        let slot = Self;
        (WAITING.fetch_add(1, Ordering::SeqCst) < MOST_WAITING).then_some(slot)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::SeqCst);
    }
}

pub fn online(text: &str, hindi: bool, gender: Gender, limit: Duration) -> Result<Vec<u8>> {
    let text = text.to_string();
    first_answer(limit, NEXT_ASK, move || ask_online(&text, hindi, gender))
}

fn first_answer(limit: Duration, wait: Duration, ask: impl Fn() -> Result<Vec<u8>> + Send + Sync + 'static) -> Result<Vec<u8>> {
    let ask = Arc::new(ask);
    let (tx, rx) = channel();
    let started = Instant::now();
    let (mut asked, mut open, mut problem) = (0, 0, anyhow!("timed out"));
    loop {
        if asked < MOST_ASKS {
            let slot = Slot::take();
            if slot.is_none() && open == 0 {
                bail!("earlier requests are still stuck");
            }
            asked += 1;
            if let Some(slot) = slot {
                open += 1;
                let (ask, tx) = (ask.clone(), tx.clone());
                std::thread::Builder::new().name("tts-online".into()).spawn(move || {
                    let _slot = slot;
                    let _ = tx.send(ask());
                })?;
            }
        }
        let left = limit.saturating_sub(started.elapsed());
        match rx.recv_timeout(if asked < MOST_ASKS { left.min(wait) } else { left }) {
            Ok(Ok(audio)) => return Ok(audio),
            Ok(Err(e)) => {
                open -= 1;
                problem = e;
                if asked == MOST_ASKS && open == 0 {
                    return Err(problem);
                }
            }
            Err(_) if started.elapsed() >= limit => return Err(problem),
            Err(_) => {}
        }
    }
}

fn ask_online(text: &str, hindi: bool, gender: Gender) -> Result<Vec<u8>> {
    let voice = if hindi {
        gender.pick("hi-IN, MadhurNeural", "hi-IN, SwaraNeural")
    } else {
        gender.pick("en-IN, PrabhatNeural", "en-IN, NeerjaNeural")
    };
    let config = SpeechConfig {
        voice_name: format!("Microsoft Server Speech Text to Speech Voice ({voice})"),
        audio_format: "audio-24khz-48kbitrate-mono-mp3".into(),
        pitch: 0,
        rate: 0,
        volume: 0,
    };
    let escaped = text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let audio = msedge_tts::tts::client::connect()?.synthesize(&escaped, &config)?.audio_bytes;
    ensure!(!audio.is_empty(), "no audio returned");
    Ok(audio)
}

#[cfg(windows)]
pub fn offline(text: &str, hindi: bool, gender: Gender) -> Result<Vec<u8>> {
    use windows::Media::SpeechSynthesis::{SpeechSynthesizer, VoiceGender, VoiceInformation};
    use windows::Storage::Streams::DataReader;
    use windows::core::HSTRING;

    let synth = SpeechSynthesizer::new()?;
    let voices: Vec<VoiceInformation> = SpeechSynthesizer::AllVoices()?.into_iter().collect();
    let wanted = if gender == Gender::Male { VoiceGender::Male } else { VoiceGender::Female };
    let known: Vec<(String, bool)> =
        voices.iter().map(|v| (v.Language().map(|l| l.to_string()).unwrap_or_default(), v.Gender().is_ok_and(|g| g == wanted))).collect();
    let chosen = pick(&known, hindi);
    if let Some(i) = chosen {
        synth.SetVoice(&voices[i])?;
    }
    let readable = readable(text, chosen.map(|i| known[i].0.as_str()));
    let stream = synth.SynthesizeTextToStreamAsync(&HSTRING::from(readable))?.join()?;
    let size = u32::try_from(stream.Size()?)?;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0; size as usize];
    reader.ReadBytes(&mut bytes)?;
    ensure!(bytes.len() > EMPTY_WAV, "the Windows voice returned silence");
    Ok(bytes)
}

fn readable(text: &str, language: Option<&str>) -> String {
    if language == Some("hi-IN") { text.to_string() } else { transliterate(text) }
}

fn pick(voices: &[(String, bool)], hindi: bool) -> Option<usize> {
    let order: &[(&str, bool)] = if hindi {
        &[("hi-IN", true), ("hi-IN", false), ("en-IN", true)]
    } else {
        &[("en-IN", true), ("en-US", true), ("en-GB", true), ("en-IN", false), ("en-US", false)]
    };
    order.iter().find_map(|(lang, must_match)| voices.iter().position(|(l, matches)| l == lang && (*matches || !must_match)))
}

#[derive(Default)]
pub struct Cutter {
    held: String,
    given: usize,
}

const FIRST_PIECE: usize = 6;
const FIRST_CLAUSE: usize = 14;
const FIRST_LONGEST: usize = 90;
const PIECE: usize = 60;
const LONGEST_PIECE: usize = 220;

impl Cutter {
    pub fn push(&mut self, text: &str) -> Vec<String> {
        self.held.push_str(text);
        let mut pieces = Vec::new();
        while let Some(at) = self.boundary() {
            let rest = self.held.split_off(at);
            pieces.extend(self.give(rest));
        }
        pieces
    }

    pub fn finish(&mut self) -> Option<String> {
        self.give(String::new())
    }

    fn give(&mut self, rest: String) -> Option<String> {
        let piece = std::mem::replace(&mut self.held, rest);
        let piece = piece.trim();
        if piece.is_empty() || self.given >= MAX_CHARS {
            return None;
        }
        self.given += piece.chars().count();
        Some(piece.to_string())
    }

    fn boundary(&self) -> Option<usize> {
        let least = if self.given == 0 { FIRST_PIECE } else { PIECE };
        let mut soft = None;
        let mut chars = self.held.char_indices().enumerate().peekable();
        while let Some((count, (at, c))) = chars.next() {
            let next = chars.peek().map(|(_, (_, next))| *next);
            let end = at + c.len_utf8();
            let stop = match c {
                '\n' => true,
                '.' => next.is_some_and(char::is_whitespace) && !abbreviated(&self.held[..at]),
                '!' | '?' | '।' => next.is_some_and(char::is_whitespace),
                _ => false,
            };
            if stop && count + 1 >= least {
                return Some(end);
            }
            let clause = matches!(c, ',' | ';' | ':' | '—') && next.is_some_and(char::is_whitespace);
            if self.given == 0 && clause && count + 1 >= FIRST_CLAUSE {
                return Some(end);
            }
            if matches!(c, ',' | ';' | ' ') {
                soft = Some(end);
            }
            if count >= if self.given == 0 { FIRST_LONGEST } else { LONGEST_PIECE } {
                return soft;
            }
        }
        None
    }
}

fn abbreviated(before: &str) -> bool {
    let word = before.rsplit(char::is_whitespace).next().unwrap_or("");
    word.chars().all(|c| c.is_ascii_digit()) || word.chars().count() == 1 || matches!(word, "Dr" | "Mr" | "Mrs" | "Ms" | "St" | "vs" | "No")
}

pub fn speakable(text: &str) -> String {
    let mut out = String::new();
    for word in text.split_whitespace() {
        if word.contains("://") {
            continue;
        }
        let w: String = word.chars().filter(|c| c.is_alphanumeric() || is_devanagari(*c) || ".,!?;:'\"%&+/-₹$€@()".contains(*c)).collect();
        if w.chars().any(|c| c.is_alphanumeric() || is_devanagari(c)) {
            if !out.is_empty() {
                out.push(' ');
            }
            out.push_str(w.trim_start_matches('-'));
        }
        if out.chars().count() > MAX_CHARS {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hindi_stays_audible_without_a_hindi_voice() {
        assert_eq!(readable("नमस्ते सर", Some("hi-IN")), "नमस्ते सर");
        let latin = readable("नमस्ते सर, 5 baje", Some("en-IN"));
        assert!(latin.is_ascii() && latin.contains("5 baje"), "{latin}");
    }

    #[test]
    #[ignore = "uses the online voice"]
    fn online_voices_answer() {
        for (text, hindi) in [("नमस्ते सर", true), ("Good morning, Sir", false)] {
            for gender in [Gender::Male, Gender::Female] {
                assert!(super::online(text, hindi, gender, Duration::from_secs(20)).unwrap().len() > 5_000, "{text} {gender:?}");
            }
        }
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "uses the voices installed in Windows"]
    fn windows_voice_reads_hindi() {
        for (text, hindi) in [("नोवा, क्रोम खोलो", true), ("Good morning, Sir", false)] {
            for gender in [Gender::Male, Gender::Female] {
                assert!(super::offline(text, hindi, gender).unwrap().len() > 20_000, "{text} {gender:?}");
            }
        }
    }

    #[test]
    fn prefers_a_voice_of_the_chosen_gender() {
        let v = |l: &str, m: bool| (l.to_string(), m);
        assert_eq!(pick(&[v("en-IN", false), v("en-US", false), v("en-IN", true)], false), Some(2));
        assert_eq!(pick(&[v("en-IN", false), v("en-US", true)], false), Some(1));
        assert_eq!(pick(&[v("hi-IN", false), v("en-IN", true)], true), Some(0));
        assert_eq!(pick(&[v("hi-IN", false), v("hi-IN", true)], true), Some(1));
        assert_eq!(pick(&[v("de-DE", true)], false), None);
    }

    #[test]
    fn a_dropped_or_stuck_voice_request_is_asked_again() {
        let ms = Duration::from_millis;
        let count = Arc::new(AtomicUsize::new(0));
        let calls = |plan: fn(usize) -> Result<Vec<u8>>| {
            let count = count.clone();
            count.store(0, Ordering::SeqCst);
            move || plan(count.fetch_add(1, Ordering::SeqCst))
        };
        let dropped = calls(|n| if n == 0 { Err(anyhow!("reset")) } else { Ok(vec![1]) });
        assert_eq!(first_answer(ms(2000), ms(500), dropped).unwrap(), [1]);
        let stuck = calls(|n| {
            if n == 0 {
                std::thread::sleep(Duration::from_millis(1500));
            }
            Ok(vec![n as u8])
        });
        let started = Instant::now();
        assert_eq!(first_answer(ms(2000), ms(50), stuck).unwrap(), [1]);
        assert!(started.elapsed() < ms(1000));
        let started = Instant::now();
        let error = first_answer(ms(2000), ms(500), calls(|_| Err(anyhow!("refused")))).unwrap_err();
        assert!(error.to_string().contains("refused") && started.elapsed() < ms(1000));
        assert_eq!(count.load(Ordering::SeqCst), MOST_ASKS);
    }

    #[test]
    fn waits_less_while_the_voice_service_is_down() {
        let long = "a".repeat(900);
        assert!(patience("Theek hai Sir.", false) < Duration::from_millis(4500));
        assert!(patience(&long, false) > Duration::from_secs(9));
        assert_eq!(patience(&long, true), PATIENCE_WHILE_DOWN);
    }

    #[test]
    fn follows_the_loudness() {
        let mut sound = vec![0.0; 100];
        sound.extend(vec![0.3; 100]);
        let levels = envelope(&sound, 100);
        assert_eq!(levels[0], 0);
        assert!(levels[1] > 60);
    }

    #[test]
    fn speech_starts_with_the_first_sentence() {
        let mut cutter = Cutter::default();
        assert!(cutter.push("सर, वॉल्यूम अब 60").is_empty());
        assert_eq!(cutter.push("% है। और कुछ"), ["सर, वॉल्यूम अब 60% है।"]);
        assert_eq!(cutter.finish().as_deref(), Some("और कुछ"));
        assert_eq!(cutter.finish(), None);

        let mut cutter = Cutter::default();
        assert_eq!(cutter.push("A black hole is a place, so heavy, that light stays in. "), ["A black hole is a place,"]);
        assert_eq!(cutter.finish().as_deref(), Some("so heavy, that light stays in."));

        let text = "Dr. Rao is here. This is one sentence. This is the second one, a bit longer than that. 1. First point\n2. Second";
        for size in [1, 7, 500] {
            let mut cutter = Cutter::default();
            let letters: Vec<char> = text.chars().collect();
            let mut pieces: Vec<String> = letters.chunks(size).flat_map(|c| cutter.push(&c.iter().collect::<String>())).collect();
            pieces.extend(cutter.finish());
            assert_eq!(
                pieces,
                ["Dr. Rao is here.", "This is one sentence. This is the second one, a bit longer than that.", "1. First point\n2. Second"],
                "{size}"
            );
        }
        let mut cutter = Cutter::default();
        let pieces = cutter.push(&"word ".repeat(400));
        assert!(pieces.iter().all(|p| p.chars().count() <= LONGEST_PIECE + 1));
        assert!(pieces.iter().map(|p| p.chars().count()).sum::<usize>() <= MAX_CHARS + LONGEST_PIECE);
    }

    #[test]
    fn strips_markup() {
        assert_eq!(speakable("**Sir**, dekhiye: https://x.y/z 🎵\n- `code` #1"), "Sir, dekhiye: code 1");
        assert_eq!(speakable("🎵 — * "), "");
        assert_eq!(speakable("नमस्ते सर।"), "नमस्ते सर।");
    }
}
