use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use tokio::sync::mpsc::UnboundedReceiver;

use super::{Asked, Inner};
use crate::bundles;
use crate::config::VoiceFrom;
use crate::download::Bundle;
use crate::events::{Event, State, SystemView, TrainingView};
use crate::nlu::apps::AppIndex;
use crate::nlu::is_murmur;
use crate::router::Router;
use crate::voice::echo::echoes;
use crate::voice::input::{Control, VoiceEvent};
use crate::voice::repair::repair;
use crate::voice::speaker::{self, Output};
use crate::{gaming, system};

const TICK: Duration = Duration::from_secs(3);
const OWN_WORDS_LINGER: Duration = Duration::from_secs(60);
const EMBEDDER_IDLE: Duration = Duration::from_secs(120);
const VOICE_IDLE: Duration = Duration::from_secs(300);

impl Inner {
    pub(super) fn spawn_background(this: &Arc<Self>, mut voice: UnboundedReceiver<VoiceEvent>, mut speech: UnboundedReceiver<Output>) {
        gaming::set_quiet(false);
        this.apply_voice();

        let i = this.clone();
        tokio::task::spawn_blocking(move || {
            *i.apps.write() = AppIndex::new(system::installed_apps());
            i.attach_embedder();
        });

        let i = this.clone();
        tokio::spawn(async move {
            while let Some(e) = voice.recv().await {
                Self::on_voice(&i, e);
            }
        });

        let i = this.clone();
        tokio::spawn(async move {
            let mut talking = false;
            while let Some(output) = speech.recv().await {
                let on = match output {
                    Output::Talking(on) => on,
                    Output::Level(level) => {
                        i.emit_level(level);
                        continue;
                    }
                };
                i.voice.send(Control::Speaking(on));
                if on {
                    i.set_state(State::Speaking);
                } else if talking && *i.state.lock() == State::Speaking {
                    i.set_state(State::Idle);
                    i.follow_up();
                }
                talking = on;
            }
        });

        let i = this.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(TICK);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            let mut clear = 0;
            let mut ticks = 0u64;
            loop {
                tick.tick().await;
                ticks += 1;
                i.look_around(ticks).await;
                let enabled = i.settings.read().pause_while_gaming;
                if enabled && gaming::fullscreen_app_running() {
                    clear = 0;
                    i.set_gaming(true);
                } else {
                    clear += 1;
                    if clear >= 2 {
                        i.set_gaming(false);
                    }
                }
                i.embedder.unload_after(EMBEDDER_IDLE);
                speaker::unload_local_after(VOICE_IDLE);
                if i.visible.load(Ordering::SeqCst) && !i.gaming.load(Ordering::SeqCst) || i.link.connected() > 0 {
                    i.refresh_status();
                }
            }
        });
    }

    pub(super) fn attach_embedder(self: &Arc<Self>) {
        if !bundles::SEARCH.installed(&self.paths.models()) {
            return;
        }
        if let Err(e) = self.knowledge.lock().set_embedder(self.embedder.clone()) {
            tracing::warn!(error = %format!("{e:#}"), "smart search unavailable, keyword search stays active");
        }
        self.emit_knowledge();
        if self.router.read().is_none() {
            Self::start_training(self);
        }
    }

    pub(super) fn apply_voice(&self) {
        let s = self.settings.read();
        let models = self.paths.models();
        let ears = s.voice_input.then(|| bundles::usable_voice(s.speech_model, &models)).flatten();
        self.voice.send(Control::Listen(ears.map(|model| bundles::ears(model, &models))));
        self.voice.send(Control::Owner(bundles::owner(&models, self.paths.voiceprint(), s.only_my_voice)));
        let local = s.voice_output && s.voice_from == VoiceFrom::Pc && bundles::SPEECH.installed(&models);
        speaker::use_local(local.then(|| bundles::SPEECH.dir(&models)));
    }

    pub(super) fn set_gaming(&self, on: bool) {
        if self.gaming.swap(on, Ordering::SeqCst) == on {
            return;
        }
        tracing::info!(on, "game mode");
        self.voice.send(Control::Suspend(on));
        self.embedder.pause(on);
        speaker::pause_local(on);
        if on {
            self.stop_training.store(true, Ordering::SeqCst);
        }
        gaming::set_quiet(on);
        self.system.lock().gaming = on;
        self.emit(Event::System { system: self.system.lock().clone() });
    }

    pub(super) fn refresh_status(&self) {
        let s = self.status.lock().read();
        let view = {
            let mut v = self.system.lock();
            *v = SystemView { cpu: s.cpu, ram: s.ram, battery: s.battery, charging: s.charging, ..v.clone() };
            v.clone()
        };
        self.emit(Event::System { system: view });
    }

    pub(super) fn get_ready(&self) {
        if self.talks() {
            self.speaker.warm();
        }
        let ep = self.endpoints();
        if ep.gemini_key.is_some() && !ep.prefer_local {
            self.brain.warm(&ep);
        }
    }

    fn on_voice(this: &Arc<Self>, e: VoiceEvent) {
        let microphone = |name: Option<String>| {
            this.system.lock().microphone = name;
            this.emit(Event::System { system: this.system.lock().clone() });
        };
        match e {
            VoiceEvent::Ready(name) => microphone(Some(name)),
            VoiceEvent::Stopped => {
                microphone(None);
                if *this.state.lock() == State::Listening {
                    this.set_state(State::Idle);
                }
            }
            VoiceEvent::Wake => {
                if this.control.lock().is_none() {
                    this.cancel();
                }
                this.set_state(State::Listening);
                this.get_ready();
            }
            VoiceEvent::Idle => {
                if *this.state.lock() == State::Listening {
                    this.set_state(State::Idle);
                }
            }
            VoiceEvent::Command(heard) => {
                let own = this.last_reply().is_some_and(|(said, at)| {
                    chrono::Local::now().timestamp_millis() - at < OWN_WORDS_LINGER.as_millis() as i64 && echoes(&said, &heard)
                });
                if own {
                    tracing::info!("heard its own words, ignored");
                    if *this.state.lock() == State::Listening {
                        this.set_state(State::Idle);
                    }
                    return;
                }
                let text = repair(&heard, &this.apps.read());
                if this.pending.lock().is_none() && is_murmur(&text) {
                    if *this.state.lock() == State::Listening {
                        this.set_state(State::Idle);
                    }
                    return;
                }
                let i = this.clone();
                tokio::spawn(async move { Self::take_turn(&i, text, Asked::Voice).await });
            }
            VoiceEvent::Level(level) => this.emit_level(level),
            VoiceEvent::Problem(text) => this.notice("error", text),
            VoiceEvent::Owner(owner) => {
                this.system.lock().owner = owner;
                this.emit(Event::System { system: this.system.lock().clone() });
            }
        }
    }

    pub(super) async fn download(this: Arc<Self>, bundle: &'static Bundle) {
        let total = bundle.total() as f32;
        let last = parking_lot::Mutex::new(-1.0f32);
        let result = bundle
            .install(&this.paths.models(), |done| {
                let p = done as f32 / total;
                let mut last = last.lock();
                if p - *last >= 0.005 {
                    *last = p;
                    this.downloads.lock().entry(bundle.name).or_default().progress = Some(p.min(1.0));
                    this.emit(Event::Bundles { bundles: this.bundle_views() });
                }
            })
            .await;
        {
            let mut d = this.downloads.lock();
            let entry = d.entry(bundle.name).or_default();
            entry.progress = None;
            entry.error = result.as_ref().err().map(|e| format!("{e:#}"));
        }
        if result.is_ok() {
            if bundle.name == "search" {
                let i = this.clone();
                let _ = tokio::task::spawn_blocking(move || i.attach_embedder()).await;
            } else {
                this.apply_voice();
            }
        }
        this.emit(Event::Bundles { bundles: this.bundle_views() });
    }

    pub(super) fn start_training(this: &Arc<Self>) {
        {
            let mut t = this.training.lock();
            if t.running {
                return;
            }
            *t = TrainingView { running: true, trained_accuracy: t.trained_accuracy, ..Default::default() };
        }
        this.stop_training.store(false, Ordering::SeqCst);
        let i = this.clone();
        tokio::task::spawn_blocking(move || {
            let result = Router::train(i.embedder.as_ref(), |e| {
                let mut t = i.training.lock();
                (t.epoch, t.epochs, t.train_loss, t.val_loss) = (e.epoch, e.epochs, e.train_loss, e.val_loss);
                (t.val_accuracy, t.experts) = (e.val_accuracy, e.experts);
                if e.epoch % 5 == 0 {
                    i.emit(Event::Training { training: t.clone() });
                }
                !i.stop_training.load(Ordering::SeqCst)
            })
            .and_then(|r| {
                if let Some(r) = &r {
                    r.save(&i.paths.router())?;
                }
                Ok(r)
            });
            let mut t = i.training.lock();
            t.running = false;
            match result {
                Ok(Some(r)) => {
                    t.trained_accuracy = Some(r.accuracy);
                    *i.router.write() = Some(r);
                }
                Ok(None) => {}
                Err(e) => t.error = Some(format!("{e:#}")),
            }
            i.emit(Event::Training { training: t.clone() });
        });
    }
}
