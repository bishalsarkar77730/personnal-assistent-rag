use crate::desk::Area;
use serde::Serialize;

use crate::browsers::Browser;
use crate::config::Settings;
use crate::files::FileHit;
use crate::knowledge::Stats;
use crate::link::PhonesView;
use crate::storage::StorageView;
use crate::voice::owner::OwnerView;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker {
    User,
    Assistant,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Local,
    Cloud,
    Web,
    Device,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Idle,
    Thinking,
    Searching,
    Listening,
    Speaking,
}

#[derive(Clone, Serialize)]
pub struct ChatMessage {
    pub id: u64,
    pub role: Speaker,
    pub text: String,
    pub at: i64,
    pub streaming: bool,
    pub source: Option<Source>,
    pub files: Vec<FileHit>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SystemView {
    pub cpu: f32,
    pub ram: f32,
    pub battery: Option<u8>,
    pub charging: bool,
    pub gaming: bool,
    pub microphone: Option<String>,
    pub owner: OwnerView,
}

#[derive(Debug, Clone, Serialize)]
pub struct BundleView {
    pub name: &'static str,
    pub title: &'static str,
    pub bytes: u64,
    pub installed: bool,
    pub progress: Option<f32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TrainingView {
    pub running: bool,
    pub epoch: usize,
    pub epochs: usize,
    pub train_loss: f32,
    pub val_loss: f32,
    pub val_accuracy: f32,
    pub experts: [f32; 3],
    pub trained_accuracy: Option<f32>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConfirmView {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Moment {
    pub state: State,
    pub text: String,
}

#[derive(Clone, Serialize)]
pub struct Snapshot {
    pub version: &'static str,
    pub messages: Vec<ChatMessage>,
    pub state: State,
    pub settings: Settings,
    pub has_key: bool,
    pub graphics_card: Option<&'static str>,
    pub bundles: Vec<BundleView>,
    pub knowledge: Stats,
    pub system: SystemView,
    pub training: TrainingView,
    pub pending_confirm: Option<ConfirmView>,
    pub browsers: Vec<Browser>,
    pub default_browser: Option<String>,
    pub app_names: Vec<String>,
    pub storage: StorageView,
    pub phones: PhonesView,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlStatus {
    Looking,
    Acting,
    Asking,
    Paused,
    Done,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Mark {
    pub area: Area,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ControlView {
    pub task: String,
    pub step: String,
    pub status: ControlStatus,
    pub guide: bool,
    pub marks: Vec<Mark>,
}

#[derive(Clone, Serialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Event {
    Control {
        control: Option<ControlView>,
    },
    Message {
        message: ChatMessage,
    },
    Delta {
        id: u64,
        text: String,
    },
    Restart {
        id: u64,
    },
    Done {
        message: ChatMessage,
    },
    State {
        state: State,
    },
    Level {
        level: u8,
    },
    System {
        system: SystemView,
    },
    Bundles {
        bundles: Vec<BundleView>,
    },
    Training {
        training: TrainingView,
    },
    Knowledge {
        knowledge: Stats,
    },
    Settings {
        settings: Settings,
        has_key: bool,
    },
    Phones {
        phones: PhonesView,
    },
    Watched {
        phone: Option<String>,
    },
    Confirm {
        confirm: Option<ConfirmView>,
    },
    Notice {
        level: &'static str,
        text: String,
    },
    Cleared,
    #[serde(skip)]
    Browse {
        url: String,
    },
}
