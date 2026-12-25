use anyhow::Result;
use serde::Serialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Element {
    pub id: u32,
    pub role: String,
    pub name: String,
    pub value: Option<String>,
    pub area: Area,
    pub enabled: bool,
    pub focused: bool,
    pub selected: bool,
    pub secret: bool,
}

#[derive(Debug, Clone)]
pub struct Picture {
    pub jpeg: Vec<u8>,
    pub area: Area,
}

#[derive(Debug, Clone, Default)]
pub struct View {
    pub app: String,
    pub title: String,
    pub windows: Vec<String>,
    pub elements: Vec<Element>,
    pub truncated: bool,
    pub picture: Option<Picture>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    Element(u32),
    Point { x: f32, y: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Click { target: Target, button: Button, count: u8 },
    Type { text: String, target: Option<Target>, replace: bool },
    Keys(String),
    Scroll { target: Option<Target>, amount: i32 },
    Drag { from: Target, to: Target },
    Focus(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Interrupt {
    Escape,
    Mouse,
}

pub trait Desk: Send + Sync {
    fn look(&self, picture: bool) -> Result<View>;
    fn act(&self, action: &Action) -> Result<()>;
    fn settle(&self, limit: std::time::Duration);
    fn locate(&self, target: Target) -> Result<Area>;
    fn interrupted(&self) -> Option<Interrupt>;
}
