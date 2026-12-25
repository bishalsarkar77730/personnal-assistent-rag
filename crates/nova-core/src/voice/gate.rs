use std::time::{Duration, Instant};

use crate::nlu::text::{Token, fold, tokenize, within_distance};

#[derive(Debug, PartialEq, Eq)]
pub enum Heard {
    Ignore,
    Wake,
    Command(String),
}

#[derive(Default)]
pub struct WakeGate {
    open_until: Option<Instant>,
}

const AWAIT_COMMAND: Duration = Duration::from_secs(8);

impl WakeGate {
    pub fn open(&mut self, now: Instant, window: Duration) {
        self.open_until = Some(now + window);
    }

    pub fn close(&mut self) {
        self.open_until = None;
    }

    pub fn is_open(&self, now: Instant) -> bool {
        self.open_until.is_some_and(|t| now < t)
    }

    pub fn hear_twice(&mut self, wake: &str, careful: &str, started: Instant) -> Heard {
        if calls(careful) || !calls(wake) {
            return self.hear(careful, started);
        }
        let tokens = tokenize(careful);
        let skip = tokens.iter().take_while(|t| is_greeting(t)).count();
        let sounds_like =
            |t: &Token| t.key.starts_with(['n', 'm']) && t.key.contains(['o', 'u', 'a']) && within_distance(&t.key, "nova", 3);
        let named = tokens.get(skip).is_some_and(sounds_like);
        let first = if named { skip + 1 } else { skip };
        match tokens.get(first) {
            Some(t) => {
                let command = careful[t.start..].to_string();
                self.hear(&format!("Nova {command}"), started)
            }
            None => self.hear("Nova", started),
        }
    }

    pub fn hear(&mut self, text: &str, started: Instant) -> Heard {
        let tokens = tokenize(text);
        if tokens.is_empty() {
            return Heard::Ignore;
        }
        let name = tokens.iter().position(is_name);
        if name.is_none() && !self.is_open(started) {
            return Heard::Ignore;
        }
        self.close();
        let command = match name {
            Some(i) if i + 1 < tokens.len() => &text[tokens[i + 1].start..],
            Some(i) if i > 0 && !tokens[..i].iter().all(is_greeting) => &text[..tokens[i].start],
            Some(_) => {
                self.open(started, AWAIT_COMMAND);
                return Heard::Wake;
            }
            None => text,
        };
        let command = command.trim().trim_matches([',', '.', '।', ' ', '!']);
        Heard::Command(command.to_string())
    }
}

pub fn calls(text: &str) -> bool {
    tokenize(text).iter().any(is_name)
}

fn is_greeting(t: &Token) -> bool {
    ["hey", "ok", "okay", "hello", "hi", "हे", "ओके", "हेलो"].iter().any(|g| fold(g) == t.key)
}

fn is_name(t: &Token) -> bool {
    const OLD_NAME: &str = "jarvis";
    matches!(t.key.as_str(), "nova" | "novo" | "noba" | "nuva")
        || t.key.ends_with("arvis")
        || t.key.len() >= 5 && within_distance(&t.key, OLD_NAME, 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(s: &str) -> Heard {
        Heard::Command(s.into())
    }

    #[test]
    fn needs_the_name() {
        let (mut g, t) = (WakeGate::default(), Instant::now());
        assert_eq!(g.hear("open chrome", t), Heard::Ignore);
        assert_eq!(g.hear("Hey Jarvis, open chrome.", t), cmd("open chrome"));
        assert_eq!(g.hear("जार्विस क्रोम खोलो", t), cmd("क्रोम खोलो"));
        assert_eq!(g.hear("open chrome, Jarvis", t), cmd("open chrome"));
        assert_eq!(g.hear("Jarvish volume badhao", t), cmd("volume badhao"));
        assert_eq!(g.hear("service center kahan hai", t), Heard::Ignore);
        assert_eq!(g.hear("...", t), Heard::Ignore);
    }

    #[test]
    fn answers_to_nova_in_both_scripts() {
        let (mut g, t) = (WakeGate::default(), Instant::now());
        assert_eq!(g.hear("Hey Nova, open chrome", t), cmd("open chrome"));
        assert_eq!(g.hear("नोवा, क्रोम खोलो", t), cmd("क्रोम खोलो"));
        assert_eq!(g.hear("Nowa volume badhao", t), cmd("volume badhao"));
        assert_eq!(g.hear("no way, open the door", t), Heard::Ignore);
        assert_eq!(g.hear("november mein chalenge", t), Heard::Ignore);
        assert_eq!(g.hear("Hey Nova", t), Heard::Wake);
    }

    #[test]
    fn the_careful_ear_may_misspell_the_name() {
        let (mut g, t) = (WakeGate::default(), Instant::now());
        assert_eq!(g.hear_twice("Nova, Kroom kolo", "Nomva Chrome kholo", t), cmd("Chrome kholo"));
        assert_eq!(g.hear_twice("Hey Nova volume", "Hey Nauha volume badhao", t), cmd("volume badhao"));
        assert_eq!(g.hear_twice("Nova, gana baja", "Nova gaana bajao", t), cmd("gaana bajao"));
        assert_eq!(g.hear_twice("Nova, kitne baje", "Kitne baje hain?", t), cmd("Kitne baje hain?"));
        assert_eq!(g.hear_twice("Nova, open", "Open notepad", t), cmd("Open notepad"));
        assert_eq!(g.hear_twice("Nova", "Noah", t), Heard::Wake);
        g.close();
        assert_eq!(g.hear_twice("kuch bhi", "kuch bhi", t), Heard::Ignore);
    }

    #[test]
    fn bare_name_opens_a_window_that_closes() {
        let (mut g, t) = (WakeGate::default(), Instant::now());
        assert_eq!(g.hear("Hey Jarvis", t), Heard::Wake);
        assert_eq!(g.hear("what time is it", t + Duration::from_secs(3)), cmd("what time is it"));
        assert_eq!(g.hear("and now something else", t + Duration::from_secs(4)), Heard::Ignore);
        assert_eq!(g.hear("Jarvis", t), Heard::Wake);
        assert_eq!(g.hear("too late", t + Duration::from_secs(9)), Heard::Ignore);
    }
}
