use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, ensure};
use ort::session::Session;
use ort::value::Tensor;
use serde::{Deserialize, Serialize};

use super::capture::{FRAME, RATE};
use crate::config::{load_json, save_json};
use crate::embed::{dot, normalize};
use crate::onnx;

pub const SAMPLES: u8 = 3;
pub const BINS: usize = 80;

const WINDOW: usize = 400;
const STEP: usize = 160;
const FFT: usize = 512;
const LOW_HZ: f32 = 20.0;
const EMPHASIS: f32 = 0.97;
const LOUD: f32 = 0.1;
const ABOVE_NOISE: f32 = 3.0;
const HALF: f32 = 0.5;
const MARGIN: usize = 5;

const TEACH_SECONDS: f32 = 1.5;
const BRIEF: f32 = 0.6;
const LONG: f32 = 2.0;
const STRANGER: f32 = 0.30;
const STRANGER_BRIEF: f32 = 0.15;
const OWNER: f32 = 0.45;
const AGREE: f32 = 0.35;
const PATIENCE: Duration = Duration::from_secs(60);
const IDLE: Duration = Duration::from_secs(180);

const TOO_SHORT: &str = "That was too short. Say a full sentence.";
const MIXED: &str = "Those did not sound like one person. Try again somewhere quiet.";
const NOT_HEARD: &str = "Nova did not hear you. Check the microphone and try again.";
const STOPPED: &str = "Teaching stopped because listening was paused.";
const BROKEN: &str = "The voice check could not start. Download its files again.";
const NOT_SAVED: &str = "Your voice could not be saved.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    pub id: &'static str,
    pub model: Option<PathBuf>,
    pub print: PathBuf,
    pub enforce: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnerView {
    pub known: bool,
    pub heard: Option<u8>,
    pub wanted: u8,
    pub problem: Option<String>,
}

impl Default for OwnerView {
    fn default() -> Self {
        Self { known: false, heard: None, wanted: SAMPLES, problem: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    Owner,
    Unsure,
    Stranger,
}

pub fn judge(similarity: f32, seconds: f32) -> Verdict {
    if seconds < BRIEF || !similarity.is_finite() {
        return Verdict::Unsure;
    }
    let floor = STRANGER_BRIEF + (STRANGER - STRANGER_BRIEF) * ((seconds - BRIEF) / (LONG - BRIEF)).min(1.0);
    if similarity < floor {
        Verdict::Stranger
    } else if similarity < OWNER {
        Verdict::Unsure
    } else {
        Verdict::Owner
    }
}

#[derive(Serialize, Deserialize)]
struct Print {
    model: String,
    voice: Vec<f32>,
}

pub fn known(print: &Path, id: &str) -> bool {
    read(print, id).is_some()
}

fn read(print: &Path, id: &str) -> Option<Vec<f32>> {
    load_json::<Print>(print).filter(|p| p.model == id && !p.voice.is_empty()).map(|p| p.voice)
}

pub fn spoken(samples: &[f32]) -> (&[f32], f32) {
    let levels: Vec<f32> = samples.chunks(FRAME).map(|f| (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt()).collect();
    let mut sorted = levels.clone();
    sorted.sort_by(f32::total_cmp);
    let quiet = sorted.get(sorted.len() / 10).copied().unwrap_or(0.0);
    let peak = sorted.last().copied().unwrap_or(0.0);
    let floor = (peak * LOUD).max((quiet * ABOVE_NOISE).min(peak * HALF));
    let loud = |level: &f32| *level > floor;
    let (Some(first), Some(last)) = (levels.iter().position(loud), levels.iter().rposition(loud)) else { return (&[], 0.0) };
    let from = first.saturating_sub(MARGIN) * FRAME;
    let to = ((last + 1 + MARGIN) * FRAME).min(samples.len());
    let seconds = levels.iter().filter(|level| loud(level)).count() as f32 * FRAME as f32 / RATE as f32;
    (&samples[from..to], seconds)
}

pub struct Fbank {
    window: Vec<f32>,
    filters: Vec<(usize, Vec<f32>)>,
    turns: Vec<(f32, f32)>,
}

impl Default for Fbank {
    fn default() -> Self {
        let window =
            (0..WINDOW).map(|i| (0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / (WINDOW - 1) as f64).cos()).powf(0.85) as f32).collect();
        let mel = |hz: f32| 1127.0 * (1.0 + hz / 700.0).ln();
        let (low, high) = (mel(LOW_HZ), mel(RATE as f32 / 2.0));
        let step = (high - low) / (BINS + 1) as f32;
        let filters = (0..BINS)
            .map(|bin| {
                let left = low + bin as f32 * step;
                let (centre, right) = (left + step, left + 2.0 * step);
                let weights: Vec<f32> = (0..FFT / 2)
                    .map(|i| {
                        let at = mel(i as f32 * RATE as f32 / FFT as f32);
                        if at <= left || at >= right {
                            0.0
                        } else if at <= centre {
                            (at - left) / (centre - left)
                        } else {
                            (right - at) / (right - centre)
                        }
                    })
                    .collect();
                let first = weights.iter().position(|w| *w > 0.0).unwrap_or(0);
                let last = weights.iter().rposition(|w| *w > 0.0).map_or(first, |i| i + 1);
                (first, weights[first..last].to_vec())
            })
            .collect();
        let turns = (0..FFT / 2)
            .map(|i| {
                let angle = -std::f64::consts::TAU * i as f64 / FFT as f64;
                (angle.cos() as f32, angle.sin() as f32)
            })
            .collect();
        Self { window, filters, turns }
    }
}

impl Fbank {
    pub fn frames(samples: usize) -> usize {
        if samples < WINDOW { 0 } else { 1 + (samples - WINDOW) / STEP }
    }

    pub fn features(&self, samples: &[f32]) -> Vec<f32> {
        let frames = Self::frames(samples.len());
        let mut out = Vec::with_capacity(frames * BINS);
        let (mut re, mut im) = (vec![0.0f32; FFT], vec![0.0f32; FFT]);
        for frame in 0..frames {
            let piece = &samples[frame * STEP..frame * STEP + WINDOW];
            let mean = piece.iter().sum::<f32>() / WINDOW as f32;
            re.fill(0.0);
            im.fill(0.0);
            let mut before = piece[0] - mean;
            for (i, sample) in piece.iter().enumerate() {
                let now = sample - mean;
                re[i] = (now - EMPHASIS * before) * self.window[i];
                before = now;
            }
            self.transform(&mut re, &mut im);
            for (first, weights) in &self.filters {
                let energy: f32 = weights.iter().enumerate().map(|(i, w)| w * (re[first + i].powi(2) + im[first + i].powi(2))).sum();
                out.push(energy.max(f32::EPSILON).ln());
            }
        }
        for bin in 0..BINS {
            let mean = out.iter().skip(bin).step_by(BINS).sum::<f32>() / frames.max(1) as f32;
            out.iter_mut().skip(bin).step_by(BINS).for_each(|v| *v -= mean);
        }
        out
    }

    fn transform(&self, re: &mut [f32], im: &mut [f32]) {
        let bits = FFT.trailing_zeros();
        for i in 0..FFT {
            let j = i.reverse_bits() >> (usize::BITS - bits);
            if i < j {
                re.swap(i, j);
                im.swap(i, j);
            }
        }
        let mut size = 2;
        while size <= FFT {
            let (half, stride) = (size / 2, FFT / size);
            for start in (0..FFT).step_by(size) {
                for k in 0..half {
                    let (c, s) = self.turns[k * stride];
                    let (a, b) = (start + k, start + k + half);
                    let (x, y) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                    re[b] = re[a] - x;
                    im[b] = im[a] - y;
                    re[a] += x;
                    im[a] += y;
                }
            }
            size *= 2;
        }
    }
}

pub struct Ear {
    session: Session,
    input: String,
    fbank: Fbank,
}

impl Ear {
    pub fn open(model: &Path) -> Result<Self> {
        let session = onnx::open(model)?;
        let input = session.inputs().first().context("the voice check model takes no input")?.name().to_string();
        Ok(Self { session, input, fbank: Fbank::default() })
    }

    pub fn print(&mut self, speech: &[f32]) -> Result<Vec<f32>> {
        let frames = Fbank::frames(speech.len());
        ensure!(frames >= 20, "too little speech");
        let features = Tensor::from_array(([1usize, frames, BINS], self.fbank.features(speech)))?;
        let out = self.session.run(ort::inputs![self.input.as_str() => features])?;
        let mut print = out[0].try_extract_tensor::<f32>()?.1.to_vec();
        ensure!(!print.is_empty() && print.iter().all(|v| v.is_finite()), "the voice check gave no answer");
        normalize(&mut print);
        Ok(print)
    }
}

pub fn agree(prints: &[Vec<f32>]) -> bool {
    prints.iter().enumerate().all(|(i, a)| prints[i + 1..].iter().all(|b| dot(a, b) >= AGREE))
}

pub fn centre(prints: &[Vec<f32>]) -> Vec<f32> {
    let mut centre = vec![0.0; prints.first().map_or(0, Vec::len)];
    for print in prints {
        centre.iter_mut().zip(print).for_each(|(sum, v)| *sum += v);
    }
    normalize(&mut centre);
    centre
}

struct Lesson {
    heard: Vec<Vec<f32>>,
    until: Instant,
}

#[derive(Default)]
pub struct Owner {
    check: Option<Check>,
    ear: Option<Ear>,
    used: Option<Instant>,
    voice: Option<Vec<f32>>,
    lesson: Option<Lesson>,
}

impl Owner {
    pub fn set(&mut self, check: Check) -> OwnerView {
        if self.check.as_ref().map(|c| &c.model) != Some(&check.model) {
            self.ear = None;
        }
        if check.model.is_none() {
            self.lesson = None;
        }
        self.voice = read(&check.print, check.id);
        self.check = Some(check);
        if !self.needed() {
            self.ear = None;
        }
        self.view(None)
    }

    pub fn teach(&mut self, on: bool) -> OwnerView {
        let ready = self.check.as_ref().is_some_and(|c| c.model.is_some());
        self.lesson = (on && ready).then(|| Lesson { heard: Vec::new(), until: Instant::now() + PATIENCE });
        if !self.needed() {
            self.ear = None;
        }
        self.view(None)
    }

    pub fn teaching(&self) -> bool {
        self.lesson.is_some()
    }

    pub fn rest(&mut self) -> Option<OwnerView> {
        self.ear = None;
        self.lesson.take().map(|_| self.view(Some(STOPPED)))
    }

    pub fn tick(&mut self, now: Instant) -> Option<OwnerView> {
        if self.lesson.is_none() && self.used.is_some_and(|used| now.duration_since(used) > IDLE) {
            self.ear = None;
            self.used = None;
        }
        self.lesson.take_if(|lesson| now > lesson.until).map(|_| self.view(Some(NOT_HEARD)))
    }

    pub fn learn(&mut self, speech: &[f32]) -> OwnerView {
        let (speech, seconds) = spoken(speech);
        if seconds < TEACH_SECONDS {
            return self.view(Some(TOO_SHORT));
        }
        let print = match self.print(speech) {
            Ok(print) => print,
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "voice check unavailable");
                self.lesson = None;
                return self.view(Some(BROKEN));
            }
        };
        let Some(lesson) = &mut self.lesson else { return self.view(None) };
        lesson.heard.push(print);
        lesson.until = Instant::now() + PATIENCE;
        if lesson.heard.len() < usize::from(SAMPLES) {
            return self.view(None);
        }
        let heard = self.lesson.take().map(|lesson| lesson.heard).unwrap_or_default();
        if !agree(&heard) {
            tracing::info!("the voice samples did not agree");
            return self.view(Some(MIXED));
        }
        let voice = centre(&heard);
        let Some(check) = &self.check else { return self.view(Some(NOT_SAVED)) };
        if let Err(e) = save_json(&check.print, &Print { model: check.id.into(), voice: voice.clone() }) {
            tracing::warn!(error = %format!("{e:#}"), "voice print not saved");
            return self.view(Some(NOT_SAVED));
        }
        tracing::info!("voice print saved");
        self.voice = Some(voice);
        self.view(None)
    }

    pub fn allows(&mut self, speech: &[f32]) -> bool {
        if !self.check.as_ref().is_some_and(|c| c.enforce && c.model.is_some()) {
            return true;
        }
        let Some(voice) = self.voice.clone() else { return true };
        let (speech, seconds) = spoken(speech);
        if seconds < BRIEF {
            return true;
        }
        let started = Instant::now();
        let similarity = match self.print(speech) {
            Ok(print) => dot(&print, &voice),
            Err(e) => {
                tracing::warn!(error = %format!("{e:#}"), "voice check unavailable, command accepted");
                return true;
            }
        };
        let ms = started.elapsed().as_millis() as u64;
        if judge(similarity, seconds) == Verdict::Stranger {
            tracing::info!(similarity, seconds, ms, "another voice, ignored");
            return false;
        }
        tracing::info!(similarity, seconds, ms, "voice accepted");
        true
    }

    fn needed(&self) -> bool {
        self.lesson.is_some() || self.voice.is_some() && self.check.as_ref().is_some_and(|c| c.enforce)
    }

    fn print(&mut self, speech: &[f32]) -> Result<Vec<f32>> {
        let model = self.check.as_ref().and_then(|c| c.model.clone()).context("the voice check files are missing")?;
        self.used = Some(Instant::now());
        let ear = match &mut self.ear {
            Some(ear) => ear,
            None => self.ear.insert(Ear::open(&model)?),
        };
        ear.print(speech)
    }

    fn view(&self, problem: Option<&str>) -> OwnerView {
        OwnerView {
            known: self.voice.is_some(),
            heard: self.lesson.as_ref().map(|lesson| lesson.heard.len() as u8),
            wanted: SAMPLES,
            problem: problem.map(str::to_string),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sweep() -> Vec<f32> {
        (0..4800)
            .map(|i| {
                let t = f64::from(i) / 16000.0;
                let voice = (0.1 + t) * (std::f64::consts::TAU * (200.0 * t + 9000.0 * t * t)).sin();
                (voice + 0.05 * (std::f64::consts::TAU * 5200.0 * t).sin()) as f32
            })
            .collect()
    }

    fn tone(hz: f32, seconds: f32, level: f32) -> Vec<f32> {
        (0..(seconds * RATE as f32) as usize).map(|i| level * (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin()).collect()
    }

    fn check(dir: &Path, model: Option<PathBuf>, enforce: bool) -> Check {
        Check { id: "test", model, print: dir.join("voiceprint.json"), enforce }
    }

    #[test]
    fn features_match_the_kaldi_reference() {
        let features = Fbank::default().features(&sweep());
        assert_eq!(features.len(), 28 * BINS);
        let expected = [
            (0, 0, 4.144_033),
            (0, 5, 8.084_666),
            (3, 20, 8.180_214),
            (10, 40, 7.091_242),
            (27, 79, 1.299_626),
            (14, 63, -4.547_227),
            (5, 33, 16.123_28),
        ];
        for (frame, bin, value) in expected {
            let got = features[frame * BINS + bin];
            assert!((got - value).abs() < 0.02, "frame {frame} bin {bin}: {got} instead of {value}");
        }
    }

    #[test]
    fn features_ignore_loudness_and_have_no_mean() {
        let fbank = Fbank::default();
        let hiss = |i: usize| ((i * 7919 % 2003) as f32 / 1001.5 - 1.0) * 0.01;
        let sound = |gain: f32| sweep().iter().enumerate().map(|(i, s)| (s + hiss(i)) * gain).collect::<Vec<f32>>();
        let (quiet, loud) = (fbank.features(&sound(16.0)), fbank.features(&sound(128.0)));
        assert!(quiet.iter().zip(&loud).all(|(a, b)| (a - b).abs() < 0.01));
        for bin in 0..BINS {
            let mean = quiet.iter().skip(bin).step_by(BINS).sum::<f32>() / 28.0;
            assert!(mean.abs() < 0.001, "bin {bin}: {mean}");
        }
        assert_eq!(Fbank::frames(399), 0);
        assert_eq!(Fbank::frames(400), 1);
        assert_eq!(Fbank::frames(RATE), 98);
        assert!(fbank.features(&[0.0; 100]).is_empty());
    }

    #[test]
    fn a_tone_lands_in_its_own_band() {
        let fbank = Fbank::default();
        let band = |hz: f32| {
            let mut sound = tone(hz, 0.2, 0.3);
            sound.extend(vec![0.0; RATE / 5]);
            let features = fbank.features(&sound);
            (0..BINS).max_by(|a, b| features[*a].total_cmp(&features[*b])).unwrap()
        };
        let (low, middle, high) = (band(300.0), band(1500.0), band(5000.0));
        assert!(low < middle && middle < high, "{low} {middle} {high}");
        assert!((5..15).contains(&low) && (60..75).contains(&high), "{low} {high}");
    }

    #[test]
    fn only_the_spoken_part_is_measured() {
        let mut sound = vec![0.0005; RATE];
        sound.extend(tone(220.0, 1.5, 0.2));
        sound.extend(vec![0.0005; RATE]);
        let (speech, seconds) = spoken(&sound);
        assert!((seconds - 1.5).abs() < 0.05, "{seconds}");
        assert!((speech.len() as f32 / RATE as f32 - 1.7).abs() < 0.05);
        assert_eq!(spoken(&[0.0; 4000]), (&[][..], 0.0));
        assert_eq!(spoken(&[]).1, 0.0);
    }

    #[test]
    fn another_voice_is_refused_and_doubt_is_accepted() {
        assert_eq!(judge(0.72, 3.0), Verdict::Owner);
        assert_eq!(judge(0.05, 3.0), Verdict::Stranger);
        assert_eq!(judge(-0.2, 1.2), Verdict::Stranger);
        assert_eq!(judge(0.38, 3.0), Verdict::Unsure);
        assert_eq!(judge(0.24, 3.0), Verdict::Stranger);
        assert_eq!(judge(0.24, 1.2), Verdict::Unsure);
        assert_eq!(judge(-0.5, 0.4), Verdict::Unsure);
        assert_eq!(judge(f32::NAN, 3.0), Verdict::Unsure);
    }

    #[test]
    fn samples_must_agree_before_they_become_a_print() {
        let unit = |x: f32, y: f32| {
            let mut v = vec![x, y, 0.0];
            normalize(&mut v);
            v
        };
        assert!(agree(&[unit(1.0, 0.1), unit(1.0, 0.3), unit(1.0, -0.2)]));
        assert!(!agree(&[unit(1.0, 0.1), unit(1.0, 0.3), unit(-0.2, 1.0)]));
        let middle = centre(&[unit(1.0, 0.5), unit(1.0, -0.5)]);
        assert!((middle[0] - 1.0).abs() < 1e-5 && middle[1].abs() < 1e-5);
    }

    #[test]
    fn nothing_is_refused_without_a_print_or_a_model() {
        let dir = tempfile::tempdir().unwrap();
        let speech = tone(220.0, 3.0, 0.2);
        let mut owner = Owner::default();
        assert!(owner.allows(&speech));
        assert_eq!(owner.set(check(dir.path(), None, true)), OwnerView::default());
        assert!(owner.allows(&speech));
        assert_eq!(owner.teach(true).heard, None);
        save_json(&dir.path().join("voiceprint.json"), &Print { model: "test".into(), voice: vec![1.0, 0.0] }).unwrap();
        assert!(owner.set(check(dir.path(), None, true)).known);
        assert!(owner.allows(&speech));
        assert!(owner.set(check(dir.path(), Some(dir.path().join("missing.onnx")), true)).known);
        assert!(owner.allows(&speech), "a model that cannot load must not lock the owner out");
        assert!(known(&dir.path().join("voiceprint.json"), "test"));
        assert!(!known(&dir.path().join("voiceprint.json"), "another model"));
    }

    #[test]
    fn a_lesson_waits_only_so_long() {
        let dir = tempfile::tempdir().unwrap();
        let mut owner = Owner::default();
        owner.set(check(dir.path(), Some(dir.path().join("missing.onnx")), false));
        assert_eq!(owner.teach(true).heard, Some(0));
        assert!(owner.teaching());
        assert_eq!(owner.learn(&tone(220.0, 0.5, 0.2)).problem.as_deref(), Some(TOO_SHORT));
        assert!(owner.teaching());
        assert_eq!(owner.tick(Instant::now()), None);
        let late = owner.tick(Instant::now() + PATIENCE + Duration::from_secs(1)).unwrap();
        assert_eq!((late.heard, late.problem.as_deref()), (None, Some(NOT_HEARD)));
        owner.teach(true);
        assert_eq!(owner.rest().unwrap().problem.as_deref(), Some(STOPPED));
        owner.teach(true);
        assert_eq!(owner.learn(&tone(220.0, 2.0, 0.2)).problem.as_deref(), Some(BROKEN));
        assert!(!owner.teaching());
    }

    fn recording(path: &Path) -> Vec<f32> {
        let bytes = std::fs::read(path).unwrap();
        let mut at = 12;
        while at + 8 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
            if &bytes[at..at + 4] == b"data" {
                let end = (at + 8 + size).min(bytes.len());
                return bytes[at + 8..end].as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect();
            }
            at += 8 + size + size % 2;
        }
        panic!("{} has no sound", path.display());
    }

    #[test]
    #[ignore = "needs NOVA_OWNER_MODEL and NOVA_OWNER_VOICES (16 kHz mono recordings named speaker-number.wav)"]
    fn tells_people_apart() {
        let model = PathBuf::from(std::env::var_os("NOVA_OWNER_MODEL").unwrap());
        let folder = PathBuf::from(std::env::var_os("NOVA_OWNER_VOICES").unwrap());
        let opening = Instant::now();
        let mut ear = Ear::open(&model).unwrap();
        println!("model loaded in {} ms", opening.elapsed().as_millis());
        let mut voices: std::collections::BTreeMap<String, Vec<(String, f32, Vec<f32>)>> = Default::default();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        let mut spent = Duration::ZERO;
        let mut length = 0.0;
        for file in files.iter().filter(|f| f.extension().is_some_and(|e| e == "wav")) {
            let name = file.file_stem().unwrap().to_string_lossy().into_owned();
            let sound = recording(file);
            let (speech, seconds) = spoken(&sound);
            let started = Instant::now();
            let print = ear.print(speech).unwrap();
            spent += started.elapsed();
            length += speech.len() as f32 / RATE as f32;
            let speaker = name.rsplit_once('-').unwrap().0.to_string();
            voices.entry(speaker).or_default().push((name, seconds, print));
        }
        println!("{:.0} ms for each second of speech", spent.as_secs_f32() * 1000.0 / length);
        assert!(voices.len() >= 2, "two speakers are needed");
        let (mut same, mut different, mut locked_out, mut refused, mut strangers) = (Vec::new(), Vec::new(), 0, 0, 0);
        for (owner, taught) in &voices {
            let lesson: Vec<Vec<f32>> = taught.iter().take(usize::from(SAMPLES)).map(|(_, _, print)| print.clone()).collect();
            assert!(agree(&lesson), "{owner}: the samples of one speaker must agree");
            let voice = centre(&lesson);
            for (speaker, heard) in &voices {
                let skip = if speaker == owner { usize::from(SAMPLES) } else { 0 };
                for (name, seconds, print) in heard.iter().skip(skip) {
                    let similarity = dot(print, &voice);
                    let verdict = judge(similarity, *seconds);
                    println!("{owner:>10} hears {name:<12} {seconds:>4.1} s  {similarity:>6.3}  {verdict:?}");
                    if speaker == owner {
                        same.push(similarity);
                        locked_out += usize::from(verdict == Verdict::Stranger);
                    } else {
                        different.push(similarity);
                        if *seconds >= LONG {
                            strangers += 1;
                            refused += usize::from(verdict == Verdict::Stranger);
                        }
                    }
                }
            }
        }
        let lowest = same.iter().copied().fold(f32::MAX, f32::min);
        let highest = different.iter().copied().fold(f32::MIN, f32::max);
        println!("same speaker: lowest {lowest:.3} of {}; other speakers: highest {highest:.3} of {}", same.len(), different.len());
        println!(
            "owner refused {locked_out} of {} times; another voice saying a full sentence refused {refused} of {strangers} times",
            same.len()
        );
        assert_eq!(locked_out, 0, "the owner must never be refused");
        assert!(refused * 5 >= strangers * 4, "other voices must usually be refused");
    }

    #[test]
    #[ignore = "needs NOVA_OWNER_MODEL and NOVA_OWNER_VOICES (16 kHz mono recordings named speaker-number.wav)"]
    fn learns_a_voice_and_refuses_another() {
        let model = PathBuf::from(std::env::var_os("NOVA_OWNER_MODEL").unwrap());
        let folder = PathBuf::from(std::env::var_os("NOVA_OWNER_VOICES").unwrap());
        let mut files: Vec<PathBuf> = std::fs::read_dir(&folder).unwrap().map(|f| f.unwrap().path()).collect();
        files.sort();
        let speaker = |file: &PathBuf| file.file_stem().unwrap().to_string_lossy().rsplit_once('-').unwrap().0.to_string();
        let (first, last) = (speaker(&files[0]), speaker(&files[files.len() - 1]));
        assert_ne!(first, last, "two speakers are needed");
        let said = |who: &str| files.iter().filter(|f| speaker(f) == who).map(|f| recording(f)).collect::<Vec<_>>();
        let (mine, theirs) = (said(&first), said(&last));
        let dir = tempfile::tempdir().unwrap();
        let mut owner = Owner::default();
        assert!(!owner.set(check(dir.path(), Some(model.clone()), true)).known);
        assert!(owner.allows(&theirs[0]), "nobody is refused before a voice is taught");
        assert_eq!(owner.teach(true).heard, Some(0));
        assert_eq!(owner.learn(&mine[0]).heard, Some(1));
        assert_eq!(owner.learn(&theirs[0]).heard, Some(2));
        let mixed = owner.learn(&mine[1]);
        assert_eq!((mixed.known, mixed.problem.as_deref()), (false, Some(MIXED)));
        owner.teach(true);
        owner.learn(&mine[0]);
        owner.learn(&mine[1]);
        let taught = owner.learn(&mine[2]);
        assert_eq!(taught, OwnerView { known: true, ..Default::default() });
        assert!(mine[3..].iter().all(|speech| owner.allows(speech)), "the owner is accepted");
        let full: Vec<&Vec<f32>> = theirs.iter().filter(|speech| spoken(speech).1 >= LONG).collect();
        assert!(!full.is_empty() && full.iter().all(|speech| !owner.allows(speech)), "another voice is refused");
        let mut later = Owner::default();
        assert!(later.set(check(dir.path(), Some(model.clone()), true)).known, "the print is kept");
        assert!(later.allows(&mine[3]) && !later.allows(full[0]));
        assert!(later.set(check(dir.path(), Some(model), false)).known);
        assert!(later.allows(full[0]), "nobody is refused while the switch is off");
    }
}
