mod actions;
pub(crate) mod chat;
pub mod learned;
mod lifecycle;
mod owner;
mod phone;
mod screen_task;
mod tools;

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, ensure};
use chrono::Local;
use parking_lot::{Mutex, RwLock};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};
use tokio::sync::{oneshot, watch};

use crate::browsers;
use crate::bundles;
use crate::config::{Paths, Settings, secret};
use crate::download::Bundle;
use crate::embed::LazyEmbedder;
use crate::events::{
    BundleView, ChatMessage, ConfirmView, ControlView, Event, Moment, Snapshot, Source, Speaker, State, SystemView, TrainingView,
};
use crate::files::{self, FileHit};
use crate::gpu;
use crate::guard;
use crate::habits::Habits;
use crate::knowledge::Knowledge;
use crate::lang;
use crate::link::Link;
use crate::llm::{Brain, Endpoints, LlmError, Timeouts};
use crate::nlu::PowerAction;
use crate::nlu::apps::{App, AppIndex};
use crate::notices;
use crate::persona;
use crate::router::Router;
use crate::routes::Routes;
use crate::routines::Routines;
use crate::storage::{Choice, Storage, StorageView};
use crate::system::StatusReader;
use crate::usage::Meter;
use crate::vault;
use crate::voice::input::{Control, VoiceInput};
use crate::voice::speaker;
use crate::web::Web;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Typed,
    Voice,
    Phone,
}

const FOLLOW_UP: Duration = Duration::from_secs(6);
const KEEP_MESSAGES: usize = 400;
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com";

fn gemini_url() -> String {
    #[cfg(feature = "test-endpoint")]
    if let Ok(url) = std::env::var("NOVA_TEST_ENDPOINT") {
        return url;
    }
    GEMINI_URL.into()
}

#[derive(Clone)]
pub struct Assistant {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Answer {
    text: String,
    files: Vec<FileHit>,
}

impl From<String> for Answer {
    fn from(text: String) -> Self {
        Self { text, files: Vec::new() }
    }
}

impl From<&str> for Answer {
    fn from(text: &str) -> Self {
        text.to_string().into()
    }
}

enum Ask {
    Power(PowerAction),
    Close(App),
    Reply { text: String, reply: oneshot::Sender<bool> },
}

impl Ask {
    fn text(&self) -> String {
        match self {
            Self::Power(action) => actions::confirm_text(*action).into(),
            Self::Close(app) => actions::close_text(app),
            Self::Reply { text, .. } => text.clone(),
        }
    }
}

struct Pending {
    ask: Ask,
    asked: Instant,
}

#[derive(Default, Clone)]
struct DownloadState {
    progress: Option<f32>,
    error: Option<String>,
}

struct Inner {
    me: Weak<Inner>,
    link: Link,
    quiet: AtomicBool,
    followed: AtomicBool,
    viewers: Mutex<Vec<String>>,
    talking_with: AtomicBool,
    paths: Paths,
    storage: Storage,
    events: UnboundedSender<Event>,
    settings: RwLock<Settings>,
    key: RwLock<Option<String>>,
    brain: Brain,
    http: reqwest::Client,
    web: Web,
    knowledge: Mutex<Knowledge>,
    habits: Mutex<Habits>,
    routes: Mutex<Routes>,
    routines: Mutex<Routines>,
    meter: Mutex<Meter>,
    by_learning: AtomicBool,
    battery: Mutex<notices::Battery>,
    arrivals: Mutex<notices::Downloads>,
    last_habit: Mutex<Option<String>>,
    earlier_habit: Mutex<Option<String>>,
    embedder: Arc<LazyEmbedder>,
    router: RwLock<Option<Router>>,
    apps: RwLock<AppIndex>,
    messages: Mutex<Vec<ChatMessage>>,
    next_id: AtomicU64,
    turn: tokio::sync::Mutex<()>,
    turn_id: watch::Sender<u64>,
    pending: Mutex<Option<Pending>>,
    results: Mutex<Vec<FileHit>>,
    control: Mutex<Option<ControlView>>,
    orders: Mutex<VecDeque<String>>,
    voice: VoiceInput,
    speaker: speaker::Speaker,
    spoken: Mutex<String>,
    state: Mutex<State>,
    system: Mutex<SystemView>,
    status: Mutex<StatusReader>,
    training: Mutex<TrainingView>,
    stop_training: AtomicBool,
    downloads: Mutex<HashMap<&'static str, DownloadState>>,
    visible: AtomicBool,
    gaming: AtomicBool,
}

impl Assistant {
    pub fn start(storage: Storage) -> Result<(Self, UnboundedReceiver<Event>)> {
        let paths = Paths::new(storage.root())?;
        vault::open(paths.root());
        let (events, receiver) = unbounded_channel();
        let settings = Settings::load(&paths.settings());
        guard::set(&settings.guardrails);
        persona::set(settings.voice_gender);
        let (voice_tx, voice_rx) = unbounded_channel();
        let (speech_tx, speech_rx) = unbounded_channel();
        let knowledge = Mutex::new(Knowledge::open(&paths.knowledge(), &paths.index_db())?);
        let voice = VoiceInput::spawn(move |e| {
            let _ = voice_tx.send(e);
        })?;
        let speaker = speaker::Speaker::spawn(move |o| {
            let _ = speech_tx.send(o);
        })?;
        let inner = Arc::new_cyclic(|me: &Weak<Inner>| Inner {
            link: phone::link(paths.root(), me.clone()),
            me: me.clone(),
            quiet: AtomicBool::new(false),
            followed: AtomicBool::new(false),
            viewers: Mutex::default(),
            talking_with: AtomicBool::new(false),
            knowledge,
            habits: Mutex::new(Habits::open(&paths.habits())),
            routes: Mutex::new(Routes::open(&paths.routes())),
            routines: Mutex::new(Routines::open(&paths.routines())),
            meter: Mutex::new(Meter::open(&paths.usage())),
            by_learning: AtomicBool::new(false),
            battery: Mutex::default(),
            arrivals: Mutex::default(),
            last_habit: Mutex::default(),
            earlier_habit: Mutex::default(),
            embedder: Arc::new(LazyEmbedder::new(bundles::SEARCH.dir(&paths.models()), bundles::EMBEDDER_ID)),
            router: RwLock::new(Router::load(&paths.router(), bundles::EMBEDDER_ID)),
            voice,
            speaker,
            spoken: Mutex::default(),
            settings: RwLock::new(settings),
            key: RwLock::new(secret::load()),
            brain: Brain::new(Timeouts::default()),
            http: reqwest::Client::new(),
            web: Web::default(),
            apps: RwLock::new(AppIndex::default()),
            messages: Mutex::default(),
            next_id: AtomicU64::new(1),
            turn: tokio::sync::Mutex::new(()),
            turn_id: watch::Sender::new(0),
            pending: Mutex::default(),
            results: Mutex::default(),
            control: Mutex::default(),
            orders: Mutex::default(),
            state: Mutex::new(State::Idle),
            system: Mutex::default(),
            status: Mutex::new(StatusReader::new()),
            training: Mutex::default(),
            stop_training: AtomicBool::new(false),
            downloads: Mutex::default(),
            visible: AtomicBool::new(true),
            gaming: AtomicBool::new(false),
            events,
            paths,
            storage,
        });
        inner.training.lock().trained_accuracy = inner.router.read().as_ref().map(|r| r.accuracy);
        Inner::spawn_background(&inner, voice_rx, speech_rx);
        if inner.settings.read().phone_access {
            inner.link.enable(true);
        }
        Ok((Self { inner }, receiver))
    }

    pub fn paths(&self) -> &Paths {
        &self.inner.paths
    }

    pub fn settings(&self) -> Settings {
        self.inner.settings.read().clone()
    }

    pub fn gaming(&self) -> bool {
        self.inner.gaming.load(Ordering::SeqCst)
    }

    pub fn moment(&self) -> Moment {
        let state = *self.inner.state.lock();
        let text = match state {
            State::Speaking => self.inner.spoken.lock().clone(),
            State::Thinking | State::Searching => {
                let messages = self.inner.messages.lock();
                messages.iter().rev().find(|m| m.role == Speaker::User).map(|m| speaker::speakable(&m.text)).unwrap_or_default()
            }
            State::Idle | State::Listening => String::new(),
        };
        Moment { state, text }
    }

    pub fn snapshot(&self) -> Snapshot {
        let i = &self.inner;
        Snapshot {
            version: env!("CARGO_PKG_VERSION"),
            messages: i.messages.lock().clone(),
            state: *i.state.lock(),
            settings: i.settings.read().clone(),
            has_key: i.key.read().is_some(),
            graphics_card: gpu::card(),
            bundles: i.bundle_views(),
            knowledge: i.knowledge.lock().stats(),
            system: i.system.lock().clone(),
            training: i.training.lock().clone(),
            pending_confirm: i.open_question(),
            phones: i.link.view(),
            browsers: browsers::installed(),
            default_browser: browsers::windows_default(),
            app_names: i.apps.read().names(),
            storage: i.storage.view(true),
        }
    }

    pub async fn send(&self, text: &str) {
        let text = text.trim();
        if !text.is_empty() {
            Inner::take_turn(&self.inner, text.chars().take(8000).collect(), Asked::Typed).await;
        }
    }

    pub fn stop(&self) {
        self.inner.cancel();
    }

    pub async fn answer(&self, yes: bool) {
        self.send(if yes { "haan" } else { "nahi" }).await;
    }

    pub fn control(&self) -> Option<ControlView> {
        self.inner.control.lock().clone()
    }

    pub fn clear_chat(&self) {
        self.inner.cancel();
        self.inner.messages.lock().clear();
        self.inner.results.lock().clear();
        self.inner.emit(Event::Cleared);
    }

    pub fn set_visible(&self, on: bool) {
        self.inner.visible.store(on, Ordering::SeqCst);
        if on {
            self.inner.refresh_status();
        }
    }

    pub fn save_settings(&self, mut new: Settings) -> Result<()> {
        new.city = new.city.trim().to_string();
        new.guardrails.tidy();
        new.validate()?;
        let i = &self.inner;
        if new.voice_input {
            ensure!(bundles::usable_voice(new.speech_model, &i.paths.models()).is_some(), "Download the speech files first.");
        }
        if new.only_my_voice && !i.settings.read().only_my_voice {
            i.owner_ready()?;
        }
        new.save(&i.paths.settings())?;
        guard::set(&new.guardrails);
        let new_voice = (new.voice_gender != persona::current()).then_some(new.voice_gender);
        persona::set(new.voice_gender);
        *i.settings.write() = new;
        i.link.enable(i.settings.read().phone_access);
        i.apply_voice();
        if !i.settings.read().voice_output {
            i.speaker.stop();
        } else if let Some(gender) = new_voice {
            lang::set(lang::Lang::Hindi);
            i.speak(gender.sample());
        }
        if !i.settings.read().pause_while_gaming {
            i.set_gaming(false);
        }
        i.emit_settings();
        i.emit(Event::Bundles { bundles: i.bundle_views() });
        Ok(())
    }

    pub async fn set_api_key(&self, key: &str) -> Result<()> {
        let key = key.trim().to_string();
        ensure!(!key.is_empty() && key.len() < 300 && key.chars().all(|c| c.is_ascii_graphic()), "Yeh API key sahi nahi lag rahi.");
        let mut ep = self.inner.endpoints();
        ep.gemini_key = Some(key.clone());
        match self.inner.brain.check_key(&ep).await {
            Ok(()) => {}
            Err(LlmError::Auth) => return Err(anyhow!("Google ne yeh key reject kar di.")),
            Err(LlmError::Http(404, _)) => return Err(anyhow!("Key theek hai, par model \"{}\" nahi mila.", ep.gemini_model)),
            Err(e) => return Err(anyhow!("Key check nahi ho payi: {e}")),
        }
        secret::store(&key)?;
        *self.inner.key.write() = Some(key);
        self.inner.emit_settings();
        Ok(())
    }

    pub fn clear_api_key(&self) -> Result<()> {
        secret::delete()?;
        *self.inner.key.write() = None;
        self.inner.emit_settings();
        Ok(())
    }

    pub async fn add_knowledge(&self, from: PathBuf) -> Result<usize> {
        let i = self.inner.clone();
        let n = tokio::task::spawn_blocking(move || i.knowledge.lock().import(&from)).await??;
        self.inner.emit_knowledge();
        Ok(n)
    }

    pub fn install_bundle(&self, name: &str) -> Result<()> {
        let bundle = self.inner.bundle(name)?;
        ensure!(!self.inner.gaming.load(Ordering::SeqCst), "Game ke baad download karein.");
        let i = self.inner.clone();
        {
            let mut d = i.downloads.lock();
            let entry = d.entry(bundle.name).or_default();
            if entry.progress.is_some() {
                return Ok(());
            }
            *entry = DownloadState { progress: Some(0.0), error: None };
        }
        i.emit(Event::Bundles { bundles: i.bundle_views() });
        tokio::spawn(async move { Inner::download(i, bundle).await });
        Ok(())
    }

    pub async fn remove_bundle(&self, name: &str) -> Result<()> {
        let bundle = self.inner.bundle(name)?;
        let i = self.inner.clone();
        ensure!(i.downloads.lock().get(bundle.name).is_none_or(|d| d.progress.is_none()), "Download chal raha hai.");
        if bundle.name == "voice" {
            let mut s = self.settings();
            s.voice_input = false;
            self.save_settings(s)?;
        }
        if bundle.name == "owner" {
            self.voice_check_off()?;
        }
        tokio::task::spawn_blocking(move || -> Result<()> {
            if bundle.name == "search" {
                i.knowledge.lock().clear_embedder()?;
                *i.router.write() = None;
                i.training.lock().trained_accuracy = None;
                i.embedder.pause(true);
                i.embedder.pause(i.gaming.load(Ordering::SeqCst));
            }
            if bundle.name == "speech" {
                speaker::use_local(None);
            }
            for f in bundle.files {
                let path = bundle.dir(&i.paths.models()).join(f.path);
                for attempt in 0..20 {
                    match std::fs::remove_file(&path) {
                        Ok(()) => break,
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => break,
                        Err(e) if attempt == 19 => return Err(e).context("model file abhi use mein hai"),
                        Err(_) => std::thread::sleep(Duration::from_millis(250)),
                    }
                }
            }
            i.emit(Event::Bundles { bundles: i.bundle_views() });
            i.emit_knowledge();
            i.emit(Event::Training { training: i.training.lock().clone() });
            Ok(())
        })
        .await?
    }

    pub fn train(&self) -> Result<()> {
        ensure!(bundles::SEARCH.installed(&self.inner.paths.models()), "Pehle smart search model install karein.");
        ensure!(!self.inner.gaming.load(Ordering::SeqCst), "Game ke baad train karein.");
        Inner::start_training(&self.inner);
        Ok(())
    }

    pub fn storage(&self) -> StorageView {
        self.inner.storage.view(false)
    }

    pub fn move_data(&self, folder: Option<&Path>, adopt: bool) -> Result<Choice> {
        let i = &self.inner;
        ensure!(i.downloads.lock().values().all(|d| d.progress.is_none()), "Wait for the download to finish, then try again.");
        ensure!(!i.training.lock().running, "Wait for the training to finish, then try again.");
        i.storage.request(folder, adopt)
    }

    pub fn stop_training(&self) {
        self.inner.stop_training.store(true, Ordering::SeqCst);
    }

    pub async fn visit(&self, url: String) -> Result<()> {
        self.inner.visit(url).await
    }

    pub fn open_file(&self, path: &str) -> Result<()> {
        files::open(&self.inner.known_file(path)?)
    }

    pub fn reveal_file(&self, path: &str) -> Result<()> {
        files::reveal(&self.inner.known_file(path)?)
    }
}

struct Talk {
    id: u64,
    hindi: bool,
    cutter: speaker::Cutter,
}

impl Talk {
    fn begin(inner: &Inner) -> Self {
        inner.spoken.lock().clear();
        Self { id: inner.speaker.begin(), hindi: lang::current().hindi_voice(), cutter: speaker::Cutter::default() }
    }

    fn add(&mut self, inner: &Inner, text: &str) {
        for piece in self.cutter.push(text) {
            self.give(inner, &piece);
        }
    }

    fn finish(mut self, inner: &Inner) {
        if let Some(piece) = self.cutter.finish() {
            self.give(inner, &piece);
        }
        inner.speaker.end(self.id);
    }

    fn give(&self, inner: &Inner, piece: &str) {
        {
            let mut spoken = inner.spoken.lock();
            if !spoken.is_empty() {
                spoken.push(' ');
            }
            spoken.push_str(&speaker::speakable(piece));
        }
        inner.speaker.part(self.id, piece, self.hindi);
    }
}

impl Inner {
    fn talks(&self) -> bool {
        self.settings.read().voice_output && !self.quiet.load(Ordering::SeqCst)
    }

    fn open_question(&self) -> Option<ConfirmView> {
        self.pending.lock().as_ref().map(|p| ConfirmView { text: p.ask.text() })
    }

    fn emit(&self, e: Event) {
        match &e {
            Event::Level { .. } => {}
            e => self.link.publish(e),
        }
        let _ = self.events.send(e);
    }

    fn notice(&self, level: &'static str, text: impl Into<String>) {
        self.emit(Event::Notice { level, text: text.into() });
    }

    fn speak(&self, text: &str) {
        let mut talk = Talk::begin(self);
        talk.add(self, text);
        talk.finish(self);
    }

    fn emit_level(&self, level: u8) {
        if !self.gaming.load(Ordering::SeqCst) {
            self.emit(Event::Level { level });
        }
    }

    fn set_state(&self, state: State) {
        let mut now = self.state.lock();
        if *now != state {
            *now = state;
            self.emit(Event::State { state });
        }
    }

    fn emit_settings(&self) {
        self.emit(Event::Settings { settings: self.settings.read().clone(), has_key: self.key.read().is_some() });
    }

    fn emit_knowledge(&self) {
        self.emit(Event::Knowledge { knowledge: self.knowledge.lock().stats() });
    }

    fn endpoints(&self) -> Endpoints {
        let s = self.settings.read();
        Endpoints {
            ollama_url: s.ollama_url.clone(),
            ollama_model: s.ollama_model.clone(),
            gemini_url: gemini_url(),
            gemini_model: s.gemini_model.clone(),
            gemini_key: self.key.read().clone(),
            prefer_local: s.prefer_local && !self.gaming.load(Ordering::SeqCst),
        }
    }

    fn bundle(&self, name: &str) -> Result<&'static Bundle> {
        match name {
            "search" => Ok(&bundles::SEARCH),
            "voice" => Ok(bundles::voice(self.settings.read().speech_model)),
            "speech" => Ok(&bundles::SPEECH),
            "owner" => Ok(&bundles::OWNER),
            _ => Err(anyhow!("unknown model")),
        }
    }

    fn bundle_views(&self) -> Vec<BundleView> {
        let models = self.paths.models();
        let downloads = self.downloads.lock();
        let listening = bundles::voice(self.settings.read().speech_model);
        let voice_check = ("Voice check", &bundles::OWNER);
        [("Smart search", &bundles::SEARCH), ("Voice recognition", listening), ("Nova’s voice", &bundles::SPEECH), voice_check]
            .into_iter()
            .map(|(title, b)| {
                let d = downloads.get(b.name).cloned().unwrap_or_default();
                BundleView { name: b.name, title, bytes: b.total(), installed: b.installed(&models), progress: d.progress, error: d.error }
            })
            .collect()
    }

    fn known_file(&self, path: &str) -> Result<PathBuf> {
        let shown = |f: &FileHit| f.path == path;
        let known = self.results.lock().iter().any(shown) || self.messages.lock().iter().any(|m| m.files.iter().any(shown));
        ensure!(known, "Yeh file search result mein nahi thi.");
        Ok(PathBuf::from(path))
    }

    fn push(&self, role: Speaker, text: String, source: Option<Source>, files: Vec<FileHit>, streaming: bool) -> ChatMessage {
        let message = ChatMessage {
            id: self.next_id.fetch_add(1, Ordering::SeqCst),
            role,
            text,
            at: Local::now().timestamp_millis(),
            streaming,
            source,
            files,
        };
        let mut all = self.messages.lock();
        all.push(message.clone());
        let extra = all.len().saturating_sub(KEEP_MESSAGES);
        all.drain(..extra);
        drop(all);
        self.emit(Event::Message { message: message.clone() });
        message
    }

    fn cancel(&self) {
        self.turn_id.send_modify(|id| *id += 1);
        self.speaker.stop();
        self.set_state(State::Idle);
    }

    fn say(&self, text: &str) {
        if self.quiet.load(Ordering::SeqCst) {
            return;
        }
        if self.settings.read().voice_output {
            self.speak(text);
        } else {
            self.follow_up();
        }
    }

    fn last_reply(&self) -> Option<(String, i64)> {
        self.messages.lock().iter().rev().find(|m| m.role == Speaker::Assistant).map(|m| (m.text.clone(), m.at))
    }

    fn rest(&self, time: Duration) {
        self.voice.send(Control::Rest(time));
        if *self.state.lock() == State::Speaking {
            self.speaker.stop();
        }
    }

    fn asked_back(&self) -> bool {
        self.talking_with.load(Ordering::SeqCst)
            && self.last_reply().is_some_and(|(text, _)| text.trim_end().ends_with('?'))
            && !self.followed.swap(true, Ordering::SeqCst)
    }

    fn follow_up(&self) {
        let expected = self.pending.lock().is_some() || self.asked_back();
        if !expected {
            self.followed.store(false, Ordering::SeqCst);
        }
        if expected && self.settings.read().voice_input && !self.gaming.load(Ordering::SeqCst) {
            self.voice.send(Control::FollowUp(FOLLOW_UP));
            self.set_state(State::Listening);
        }
    }
}
