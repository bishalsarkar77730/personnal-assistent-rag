use super::human::HumanEar;

pub const RATE: usize = 16_000;
pub const FRAME: usize = RATE / 50;

pub struct Resampler {
    step: f64,
    cutoff: f64,
    half: usize,
    buf: Vec<f32>,
    pos: f64,
}

impl Resampler {
    pub fn new(from: u32) -> Self {
        let step = f64::from(from) / RATE as f64;
        let half = (16.0 * step.max(1.0)).ceil() as usize;
        Self { step, cutoff: 0.95 / step.max(1.0), half, buf: vec![0.0; half], pos: half as f64 }
    }

    pub fn push(&mut self, input: &[f32], out: &mut Vec<f32>) {
        self.buf.extend_from_slice(input);
        while self.pos as usize + self.half < self.buf.len() {
            let centre = self.pos as usize;
            let mut acc = 0.0;
            for i in centre + 1 - self.half..=centre + self.half {
                let d = i as f64 - self.pos;
                let x = std::f64::consts::PI * d * self.cutoff;
                let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
                let window = 0.5 + 0.5 * (std::f64::consts::PI * d / self.half as f64).cos();
                acc += f64::from(self.buf[i]) * sinc * window * self.cutoff;
            }
            out.push(acc as f32);
            self.pos += self.step;
        }
        let drop = (self.pos as usize).saturating_sub(self.half).min(self.buf.len());
        self.buf.drain(..drop);
        self.pos -= drop as f64;
    }
}

pub struct Segmenter {
    ear: Option<HumanEar>,
    pending: Vec<f32>,
    pre_roll: Vec<f32>,
    speech: Vec<f32>,
    noise: f32,
    run: u32,
    voiced: u32,
    silent: u32,
    active: bool,
    peak: f32,
}

const PRE_ROLL: usize = 15 * FRAME;
const END_SILENCE: u32 = 35;
const MIN_VOICED: u32 = 10;
const MAX_LEN: usize = 12 * RATE;
const MIN_LEVEL: f32 = 0.004;
const PERSON: f32 = 0.5;
const STILL_A_PERSON: f32 = 0.4;
const TRAILING_OFF: f32 = 0.2;
const FAINT: f32 = 0.002;
const FAINTEST: f32 = 0.0008;

impl Default for Segmenter {
    fn default() -> Self {
        Self {
            ear: None,
            pending: Vec::new(),
            pre_roll: Vec::new(),
            speech: Vec::new(),
            noise: 0.003,
            run: 0,
            voiced: 0,
            silent: 0,
            active: false,
            peak: 0.0,
        }
    }
}

impl Segmenter {
    pub fn for_people() -> Self {
        Self { ear: Some(HumanEar::default()), ..Self::default() }
    }

    pub fn push(&mut self, samples: &[f32]) -> Vec<Vec<f32>> {
        self.pending.extend_from_slice(samples);
        let mut done = Vec::new();
        let mut frames = std::mem::take(&mut self.pending);
        let whole = frames.len() / FRAME * FRAME;
        for frame in frames[..whole].chunks(FRAME) {
            done.extend(self.frame(frame));
        }
        frames.drain(..whole);
        self.pending = frames;
        done
    }

    pub fn reset(&mut self) {
        *self = Self { noise: self.noise, ear: self.ear.take(), ..Self::default() };
    }

    fn frame(&mut self, f: &[f32]) -> Option<Vec<f32>> {
        let rms = (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt();
        let loud = match &mut self.ear {
            None => rms > (self.noise * 3.0).max(MIN_LEVEL),
            Some(ear) => {
                let voice = ear.voice(f);
                if self.active {
                    self.peak = self.peak.max(rms);
                    voice >= STILL_A_PERSON && rms > (self.noise * 2.0).max(self.peak * TRAILING_OFF).max(FAINTEST)
                } else {
                    voice >= PERSON && rms > (self.noise * 2.0).max(FAINT)
                }
            }
        };
        let rate = if rms < self.noise {
            0.2
        } else if loud {
            0.002
        } else {
            0.02
        };
        self.noise += (rms - self.noise) * rate;

        if !self.active {
            self.pre_roll.extend_from_slice(f);
            let excess = self.pre_roll.len().saturating_sub(PRE_ROLL);
            self.pre_roll.drain(..excess);
            self.run = if loud { self.run + 1 } else { 0 };
            if self.run >= 3 {
                self.active = true;
                self.peak = rms;
                self.voiced = self.run;
                self.silent = 0;
                self.speech = std::mem::take(&mut self.pre_roll);
            }
            return None;
        }
        self.speech.extend_from_slice(f);
        if loud {
            self.voiced += 1;
            self.silent = 0;
        } else {
            self.silent += 1;
        }
        if self.silent < END_SILENCE && self.speech.len() < MAX_LEN {
            return None;
        }
        self.active = false;
        self.run = 0;
        let speech = std::mem::take(&mut self.speech);
        (self.voiced >= MIN_VOICED).then_some(speech)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(hz: f32, rate: usize, secs: f32, amp: f32) -> Vec<f32> {
        (0..(rate as f32 * secs) as usize).map(|i| amp * (i as f32 * hz * std::f32::consts::TAU / rate as f32).sin()).collect()
    }
    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|s| s * s).sum::<f32>() / x.len() as f32).sqrt()
    }

    #[test]
    fn resampling_keeps_speech_and_removes_aliases() {
        for rate in [44_100usize, 48_000, 16_000, 8_000] {
            let mut r = Resampler::new(rate as u32);
            let mut out = Vec::new();
            for c in tone(440.0, rate, 1.0, 0.5).chunks(441) {
                r.push(c, &mut out);
            }
            assert!(out.len().abs_diff(RATE) < 80, "{rate}: {}", out.len());
            assert!((rms(&out[200..]) - 0.3535).abs() < 0.02, "{rate}: {}", rms(&out));
        }
        let (mut r, mut out) = (Resampler::new(48_000), Vec::new());
        r.push(&tone(12_000.0, 48_000, 1.0, 0.5), &mut out);
        assert!(rms(&out[200..]) < 0.01, "12 kHz must not fold into the speech band");
    }

    #[test]
    fn finds_utterances_in_noise_and_ignores_clicks() {
        let noise = |n: usize| (0..n).map(|i| ((i * 7919 % 200) as f32 / 100.0 - 1.0) * 0.002).collect::<Vec<_>>();
        let mut signal = noise(RATE);
        signal.extend(tone(200.0, RATE, 0.05, 0.3));
        signal.extend(noise(RATE));
        signal.extend(tone(200.0, RATE, 1.0, 0.1));
        signal.extend(noise(RATE));
        let mut s = Segmenter::default();
        let found: Vec<_> = signal.chunks(333).flat_map(|c| s.push(c)).collect();
        assert_eq!(found.len(), 1);
        let secs = found[0].len() as f32 / RATE as f32;
        assert!((1.5..2.3).contains(&secs), "{secs}");
    }

    #[test]
    fn endless_noise_is_cut_and_then_learned() {
        let mut s = Segmenter::default();
        let hum = tone(100.0, RATE, 60.0, 0.05);
        let n: usize = hum.chunks(1600).map(|c| s.push(c).len()).sum();
        assert!(n <= 3, "a fan must not be transcribed for ever: {n}");
    }
}
