use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, SyncSender, channel, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{ErrorKind, SampleFormat};

use super::capture::{RATE, Resampler, Segmenter};
use super::gate::{Heard, WakeGate, calls};
use super::owner::{Check, Owner, OwnerView};
use super::whisper::{Ears, Whisper};
use crate::system::plugged_in;

pub enum Control {
    Listen(Option<Ears>),
    Suspend(bool),
    Speaking(bool),
    FollowUp(Duration),
    Rest(Duration),
    Owner(Check),
    Teach(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VoiceEvent {
    Ready(String),
    Stopped,
    Wake,
    Idle,
    Command(String),
    Level(u8),
    Problem(String),
    Owner(OwnerView),
}

pub struct VoiceInput {
    tx: Sender<Control>,
}

const MODEL_IDLE: Duration = Duration::from_secs(180);
const MODEL_IDLE_PLUGGED_IN: Duration = Duration::from_secs(30 * 60);
const POWER_CHECK: Duration = Duration::from_secs(20);
const SILENT_DEVICE: Duration = Duration::from_secs(5);
const LEVEL_STEP: Duration = Duration::from_millis(50);
const ECHO_TAIL: Duration = Duration::from_millis(700);

impl VoiceInput {
    pub fn spawn(events: impl Fn(VoiceEvent) + Send + 'static) -> Result<Self> {
        let (tx, rx) = channel();
        std::thread::Builder::new()
            .name("voice-input".into())
            .spawn(move || Worker::new(rx, Box::new(events)).run())
            .context("cannot start voice thread")?;
        Ok(Self { tx })
    }

    pub fn send(&self, c: Control) {
        let _ = self.tx.send(c);
    }
}

struct Mic {
    _stream: cpal::Stream,
    audio: Receiver<(Instant, Vec<f32>)>,
    failed: Arc<AtomicBool>,
    resampler: Resampler,
    last_data: Instant,
}

struct Worker {
    rx: Receiver<Control>,
    emit: Box<dyn Fn(VoiceEvent) + Send>,
    ears: Option<Ears>,
    gpu_failed: bool,
    suspended: bool,
    speaking: bool,
    deaf_until: Instant,
    resting_until: Instant,
    mic: Option<Mic>,
    retry_at: Instant,
    backoff: Duration,
    wake: Option<Whisper>,
    whisper: Option<Whisper>,
    loading: Option<JoinHandle<Result<Whisper>>>,
    plugged_in: bool,
    power_checked: Instant,
    whisper_used: Instant,
    wake_used: Instant,
    segmenter: Segmenter,
    gate: WakeGate,
    gate_was_open: bool,
    level_at: Instant,
    owner: Owner,
}

impl Worker {
    fn new(rx: Receiver<Control>, emit: Box<dyn Fn(VoiceEvent) + Send>) -> Self {
        let now = Instant::now();
        Self {
            rx,
            emit,
            ears: None,
            gpu_failed: false,
            suspended: false,
            speaking: false,
            deaf_until: now,
            resting_until: now,
            mic: None,
            retry_at: now,
            backoff: Duration::from_secs(1),
            wake: None,
            whisper: None,
            loading: None,
            plugged_in: plugged_in(),
            power_checked: now,
            whisper_used: now,
            wake_used: now,
            segmenter: Segmenter::for_people(),
            gate: WakeGate::default(),
            gate_was_open: false,
            level_at: now,
            owner: Owner::default(),
        }
    }

    fn run(mut self) {
        loop {
            let next = if self.ears.is_none() || self.suspended {
                match self.rx.recv() {
                    Ok(c) => Some(c),
                    Err(_) => return,
                }
            } else {
                match self.rx.try_recv() {
                    Ok(c) => Some(c),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(_) => return,
                }
            };
            match next {
                Some(c) => self.control(c),
                None => self.listen(),
            }
        }
    }

    fn control(&mut self, c: Control) {
        match c {
            Control::Listen(ears) => {
                if ears != self.ears {
                    self.wake = None;
                    self.whisper = None;
                    self.loading = None;
                    self.gpu_failed = false;
                }
                self.ears = ears;
                self.retry_at = Instant::now();
                self.backoff = Duration::from_secs(1);
            }
            Control::Suspend(on) => self.suspended = on,
            Control::Speaking(on) => {
                self.speaking = on;
                if !on {
                    self.deaf_until = Instant::now() + ECHO_TAIL;
                }
            }
            Control::FollowUp(window) => self.gate.open(Instant::now() + ECHO_TAIL, window),
            Control::Rest(time) => self.resting_until = Instant::now() + time,
            Control::Owner(check) => {
                let view = self.owner.set(check);
                (self.emit)(VoiceEvent::Owner(view));
            }
            Control::Teach(on) => {
                let view = self.owner.teach(on);
                (self.emit)(VoiceEvent::Owner(view));
            }
        }
        if self.ears.is_none() || self.suspended {
            self.wake = None;
            self.whisper = None;
            self.loading = None;
            self.gate.close();
            self.segmenter.reset();
            if let Some(view) = self.owner.rest() {
                (self.emit)(VoiceEvent::Owner(view));
            }
            if self.mic.take().is_some() {
                (self.emit)(VoiceEvent::Stopped);
            }
        } else if self.plugged_in {
            self.start_loading();
        }
    }

    fn start_loading(&mut self) {
        let Some(ears) = self.ears.as_ref().filter(|ears| ears.gpu && !self.gpu_failed) else { return };
        if self.whisper.is_some() || self.loading.is_some() {
            return;
        }
        let model = ears.model.clone();
        self.whisper_used = Instant::now();
        self.loading = std::thread::Builder::new()
            .name("speech-model".into())
            .spawn(move || {
                let started = Instant::now();
                let whisper = Whisper::load(&model, true)?;
                whisper.warm();
                tracing::info!(ms = started.elapsed().as_millis() as u64, "speech model ready on the graphics card");
                Ok(whisper)
            })
            .ok();
    }

    fn listen(&mut self) {
        let now = Instant::now();
        if now.duration_since(self.power_checked) > POWER_CHECK {
            self.power_checked = now;
            self.plugged_in = plugged_in();
        }
        if self.loading.as_ref().is_some_and(JoinHandle::is_finished) {
            self.get_ready();
        }
        let open = self.gate.is_open(now);
        if self.gate_was_open && !open {
            (self.emit)(VoiceEvent::Idle);
        }
        self.gate_was_open = open;
        let idle = if self.plugged_in && self.on_card() { MODEL_IDLE_PLUGGED_IN } else { MODEL_IDLE };
        if self.whisper.is_some() && now.duration_since(self.whisper_used) > idle {
            self.whisper = None;
        }
        if self.wake.is_some() && now.duration_since(self.wake_used) > MODEL_IDLE {
            self.wake = None;
        }
        if let Some(view) = self.owner.tick(now) {
            (self.emit)(VoiceEvent::Owner(view));
        }

        let Some(mic) = &mut self.mic else {
            if now < self.retry_at {
                std::thread::sleep(Duration::from_millis(100));
                return;
            }
            match open_mic() {
                Ok((mic, name)) => {
                    self.mic = Some(mic);
                    self.backoff = Duration::from_secs(1);
                    (self.emit)(VoiceEvent::Ready(name));
                }
                Err(e) => {
                    if self.backoff == Duration::from_secs(1) {
                        (self.emit)(VoiceEvent::Problem(format!("Microphone unavailable: {e:#}")));
                    }
                    self.retry_at = now + self.backoff;
                    self.backoff = (self.backoff * 2).min(Duration::from_secs(30));
                }
            }
            return;
        };

        let (at, chunk) = match mic.audio.recv_timeout(Duration::from_millis(100)) {
            Ok(c) => {
                mic.last_data = now;
                c
            }
            Err(RecvTimeoutError::Timeout) if !mic.failed.load(Ordering::Relaxed) && mic.last_data.elapsed() < SILENT_DEVICE => return,
            Err(_) => {
                tracing::warn!("microphone lost, reopening");
                self.mic = None;
                self.segmenter.reset();
                self.retry_at = now + Duration::from_millis(500);
                return;
            }
        };
        if self.speaking || at < self.deaf_until || at < self.resting_until {
            self.segmenter.reset();
            return;
        }
        let mut samples = Vec::with_capacity(chunk.len());
        mic.resampler.push(&chunk, &mut samples);
        if open && self.level_at.elapsed() >= LEVEL_STEP {
            self.level_at = now;
            (self.emit)(VoiceEvent::Level(super::loudness(&samples)));
        }
        for speech in self.segmenter.push(&samples) {
            if self.owner.teaching() {
                let view = self.owner.learn(&speech);
                (self.emit)(VoiceEvent::Owner(view));
                continue;
            }
            let started = at - Duration::from_secs_f32(speech.len() as f32 / RATE as f32);
            match self.understand(&speech, started) {
                Ok(Heard::Ignore) => {}
                Ok(Heard::Wake | Heard::Command(_)) if !self.owner.allows(&speech) => self.gate.close(),
                Ok(Heard::Wake) => {
                    (self.emit)(VoiceEvent::Wake);
                    self.get_ready();
                }
                Ok(Heard::Command(c)) => (self.emit)(VoiceEvent::Command(c)),
                Err(e) => {
                    (self.emit)(VoiceEvent::Problem(format!("{e:#}")));
                    self.ears = None;
                    self.mic = None;
                    (self.emit)(VoiceEvent::Stopped);
                    return;
                }
            }
        }
    }

    fn understand(&mut self, speech: &[f32], started: Instant) -> Result<Heard> {
        let ears = self.ears.clone().ok_or_else(|| anyhow!("no speech model"))?;
        let Some(wake) = ears.wake.filter(|_| !self.gate.is_open(started)) else {
            let heard = self.recognise(speech)?;
            return Ok(heard.map_or(Heard::Ignore, |text| self.gate.hear(&text, started)));
        };
        let guard = match self.wake.take() {
            Some(guard) => guard,
            None => Whisper::load(&wake, false)?,
        };
        self.wake_used = Instant::now();
        if self.plugged_in && self.on_card() && self.whisper.is_some() {
            let (first, careful) = std::thread::scope(|s| {
                let first = s.spawn(|| guard.transcribe(speech));
                let careful = self.recognise(speech);
                (first.join().unwrap_or_else(|_| Err(anyhow!("the speech model stopped"))), careful)
            });
            self.wake = Some(guard);
            let Some(first) = first?.filter(|text| calls(text)) else { return Ok(Heard::Ignore) };
            let careful = careful?.unwrap_or_else(|| first.clone());
            return Ok(self.gate.hear_twice(&first, &careful, started));
        }
        let first = guard.transcribe(speech);
        self.wake = Some(guard);
        let first = first?;
        let Some(first) = first.filter(|text| calls(text)) else { return Ok(Heard::Ignore) };
        self.start_loading();
        let careful = self.recognise(speech)?.unwrap_or_else(|| first.clone());
        Ok(self.gate.hear_twice(&first, &careful, started))
    }

    fn on_card(&self) -> bool {
        !self.gpu_failed && self.ears.as_ref().is_some_and(|ears| ears.gpu)
    }

    fn get_ready(&mut self) {
        if let Err(e) = self.load() {
            tracing::warn!(error = %format!("{e:#}"), "speech model not ready");
        }
        self.whisper_used = Instant::now();
    }

    fn load(&mut self) -> Result<()> {
        if self.whisper.is_some() {
            return Ok(());
        }
        let ears = self.ears.clone().ok_or_else(|| anyhow!("no speech model"))?;
        let started = Instant::now();
        self.start_loading();
        let large = match self.loading.take() {
            Some(loading) => Some(loading.join().unwrap_or_else(|_| Err(anyhow!("the speech model stopped while starting")))),
            None => (!self.gpu_failed).then(|| Whisper::load(&ears.model, ears.gpu)),
        };
        self.whisper = Some(match (large, &ears.wake) {
            (Some(Ok(whisper)), _) => whisper,
            (Some(Err(e)), None) => return Err(e),
            (failed, Some(spare)) => {
                if let Some(Err(e)) = failed {
                    tracing::warn!(error = %format!("{e:#}"), "the large speech model did not start, using the small one");
                    self.gpu_failed = true;
                }
                Whisper::load(spare, false)?
            }
            (None, None) => Whisper::load(&ears.model, false)?,
        });
        tracing::info!(ms = started.elapsed().as_millis() as u64, "speech model loaded");
        Ok(())
    }

    fn recognise(&mut self, speech: &[f32]) -> Result<Option<String>> {
        self.load()?;
        self.whisper_used = Instant::now();
        let heard = self.whisper.as_ref().map_or(Ok(None), |w| w.transcribe(speech));
        tracing::info!(
            ms = self.whisper_used.elapsed().as_millis() as u64,
            seconds = speech.len() as f32 / RATE as f32,
            "speech recognised"
        );
        if heard.is_ok() || !self.on_card() {
            return heard;
        }
        tracing::warn!("the graphics card lost the speech model, starting it again");
        self.whisper = None;
        self.load()?;
        let again = self.whisper.as_ref().map_or(Ok(None), |w| w.transcribe(speech));
        if again.is_ok() || !self.on_card() {
            return again;
        }
        self.gpu_failed = true;
        self.whisper = None;
        self.load()?;
        self.whisper.as_ref().map_or(Ok(None), |w| w.transcribe(speech))
    }
}

fn open_mic() -> Result<(Mic, String)> {
    let device = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("none connected"))?;
    let name = device.description().map(|d| d.name().to_string()).unwrap_or_else(|_| "microphone".into());
    let config = device.default_input_config()?;
    let channels = usize::from(config.channels()).max(1);
    let (tx, audio) = sync_channel::<(Instant, Vec<f32>)>(1000);
    let failed = Arc::new(AtomicBool::new(false));

    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, channels, tx, &failed, |s| s),
        SampleFormat::I16 => build::<i16>(&device, &config, channels, tx, &failed, |s| f32::from(s) / 32768.0),
        SampleFormat::I32 => build::<i32>(&device, &config, channels, tx, &failed, |s| s as f32 / 2_147_483_648.0),
        SampleFormat::U8 => build::<u8>(&device, &config, channels, tx, &failed, |s| (f32::from(s) - 128.0) / 128.0),
        other => Err(anyhow!("unsupported sample format {other}")),
    }?;
    stream.play()?;
    let resampler = Resampler::new(config.sample_rate());
    Ok((Mic { _stream: stream, audio, failed, resampler, last_data: Instant::now() }, name))
}

fn build<T: cpal::SizedSample + Send + 'static>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    channels: usize,
    tx: SyncSender<(Instant, Vec<f32>)>,
    failed: &Arc<AtomicBool>,
    to_f32: fn(T) -> f32,
) -> Result<cpal::Stream> {
    let failed = failed.clone();
    Ok(device.build_input_stream(
        (*config).into(),
        move |data: &[T], _: &cpal::InputCallbackInfo| {
            let mono = data.chunks(channels).map(|f| f.iter().map(|s| to_f32(*s)).sum::<f32>() / channels as f32).collect();
            let _ = tx.try_send((Instant::now(), mono));
        },
        move |e: cpal::Error| {
            if !matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied) {
                failed.store(true, Ordering::Relaxed);
            }
        },
        None,
    )?)
}
