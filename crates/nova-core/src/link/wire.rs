use std::fmt::Write;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use tokio_tungstenite::tungstenite::Utf8Bytes;

use crate::remote::Away;
use crate::remote::hands::Hand;

pub const VERSION: u32 = 1;
pub const MAX_SAY: usize = 8000;
pub const MAX_PATH: usize = 4096;
pub const MAX_REST: u64 = 60_000;
const MAX_NAME: usize = 40;

const RELAYED: [&str; 10] = ["message", "delta", "restart", "done", "state", "system", "confirm", "control", "cleared", "settings"];

#[derive(Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromPhone {
    Pair {
        #[serde(default)]
        v: u32,
        #[serde(default)]
        device: String,
        #[serde(default)]
        name: String,
        #[serde(default)]
        commit: String,
    },
    PairReveal {
        nonce: String,
    },
    Hello {
        #[serde(default)]
        v: u32,
        #[serde(default)]
        device: String,
        #[serde(default)]
        token: String,
    },
    Say {
        text: String,
    },
    Answer {
        yes: bool,
    },
    Stop,
    Rest {
        ms: u64,
    },
    OpenFile {
        path: String,
    },
    Do {
        action: String,
    },
    ScreenOpen {
        #[serde(default)]
        monitor: usize,
    },
    ScreenClose,
    ScreenSeen {
        n: u32,
    },
    Hand(Hand),
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Reason {
    Closed,
    Busy,
    Refused,
    Timeout,
    Unknown,
    Version,
    Bad,
}

#[derive(Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ToPhone<'a> {
    PairNonce { nonce: String },
    Paired { token: String, id: &'a str, name: &'a str },
    Denied { reason: Reason },
    Did { action: &'a str, value: Option<u8>, error: Option<&'a str> },
    ScreenOn { width: usize, height: usize, monitor: usize, monitors: usize },
    ScreenOff { why: Away },
}

impl ToPhone<'_> {
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

pub fn welcome(greeting: Value, name: &str, version: &str, addresses: &[String], port: u16) -> String {
    let mut fields = match greeting {
        Value::Object(fields) => fields,
        _ => Map::new(),
    };
    fields.insert("t".into(), "welcome".into());
    fields.insert("name".into(), name.into());
    fields.insert("version".into(), version.into());
    fields.insert("addresses".into(), addresses.into());
    fields.insert("port".into(), port.into());
    Value::Object(fields).to_string()
}

pub fn event(mut event: Value) -> Option<Utf8Bytes> {
    let kind = event.get("type")?.as_str()?;
    if !RELAYED.contains(&kind) {
        return None;
    }
    if kind == "settings" {
        event = json!({ "type": "settings", "settings": {
            "voice_gender": event.pointer("/settings/voice_gender")?,
            "screen_view": event.pointer("/settings/screen_view")?,
        } });
    }
    Some(json!({ "t": "event", "event": event }).to_string().into())
}

pub fn encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

pub fn decode(text: &str) -> Option<[u8; 32]> {
    STANDARD.decode(text).ok()?.try_into().ok()
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

pub fn sha256(parts: &[&[u8]]) -> [u8; 32] {
    let mut hash = Sha256::new();
    for part in parts {
        hash.update(part);
    }
    hash.finalize().into()
}

pub fn pair_code(fingerprint: &[u8; 32], phone: &[u8; 32], pc: &[u8; 32]) -> String {
    let [a, b, c, d, ..] = sha256(&[b"nova-pair-v1", fingerprint, phone, pc]);
    format!("{:06}", u32::from_be_bytes([a, b, c, d]) % 1_000_000)
}

pub fn device_ok(id: &str) -> bool {
    (8..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

pub fn tidy_name(name: &str) -> String {
    let hidden =
        |c: char| c.is_control() || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let clean: String = name.chars().filter(|c| !hidden(*c)).take(MAX_NAME).collect();
    match clean.trim() {
        "" => "Phone".into(),
        name => name.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phones_learn_only_the_voice_from_the_settings() {
        let whole = json!({ "type": "settings", "has_key": true, "settings": { "voice_gender": "female", "screen_view": true, "city": "Kolkata", "ollama_url": "http://10.0.0.5" } });
        let sent: Value = serde_json::from_str(event(whole).unwrap().as_str()).unwrap();
        assert_eq!(
            sent,
            json!({ "t": "event", "event": { "type": "settings", "settings": { "voice_gender": "female", "screen_view": true } } })
        );
        assert!(event(json!({ "type": "settings", "settings": {} })).is_none());
        assert!(event(json!({ "type": "level", "level": 40 })).is_none());
    }
}
