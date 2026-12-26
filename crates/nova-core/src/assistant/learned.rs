use std::sync::Arc;
use std::sync::atomic::Ordering;

use anyhow::{Result, ensure};
use chrono::Local;
use serde::Serialize;

use super::actions::Outcome;
use super::{Assistant, Inner};
use crate::events::{Source, Speaker, State};
use crate::habits::Habit;
use crate::nlu::{Intent, parse};
use crate::notices::{self, Arrived, Power};
use crate::routines::Routine;
use crate::system;
use crate::tell;
use crate::usage::{Kind, Usage};

const DOWNLOADS_EVERY: u64 = 5;

#[derive(Debug, Clone, Serialize)]
pub struct Shortcut {
    pub phrase: String,
    pub does: String,
    pub ready: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScreenTask {
    pub phrase: String,
    pub task: String,
    pub steps: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LearnedView {
    pub memories: Vec<String>,
    pub shortcuts: Vec<Shortcut>,
    pub screen_tasks: Vec<ScreenTask>,
    pub routines: Vec<Routine>,
    pub usage: Usage,
}

fn today() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

fn does(habit: &Habit) -> String {
    let word = |key: &str| habit.args[key].as_str().unwrap_or_default().to_string();
    match habit.tool.as_str() {
        "open_app" => format!("opens {}", word("name")),
        "play_music" => format!("plays {}", word("query")),
        "set_volume" => format!("sets the volume to {}%", habit.args["percent"]),
        "media_control" => match word("action").as_str() {
            "next" => "skips to the next song".to_string(),
            "previous" => "goes back one song".to_string(),
            _ => "pauses or resumes what is playing".to_string(),
        },
        other => other.to_string(),
    }
}

impl Assistant {
    pub fn learned(&self) -> LearnedView {
        let i = &self.inner;
        LearnedView {
            memories: i.knowledge.lock().memories(),
            shortcuts: i.habits.lock().list().into_iter().map(|(phrase, h, ready)| Shortcut { phrase, does: does(&h), ready }).collect(),
            screen_tasks: i
                .routes
                .lock()
                .list()
                .into_iter()
                .map(|(phrase, r)| ScreenTask { phrase, steps: r.lines(), task: r.task })
                .collect(),
            routines: i.routines.lock().list(),
            usage: i.meter.lock().view(&today()),
        }
    }

    pub fn forget_memory(&self, text: &str) -> Result<()> {
        ensure!(self.inner.knowledge.lock().forget_exact(text)?, "that is no longer saved");
        self.inner.emit_knowledge();
        Ok(())
    }

    pub fn forget_shortcut(&self, phrase: &str) -> Result<()> {
        ensure!(self.inner.habits.lock().unlearn(phrase), "that is no longer saved");
        self.inner.emit_knowledge();
        Ok(())
    }

    pub fn forget_screen_task(&self, phrase: &str) -> Result<()> {
        ensure!(self.inner.routes.lock().unlearn(phrase), "that is no longer saved");
        self.inner.emit_knowledge();
        Ok(())
    }

    pub fn save_routine(&self, name: &str, steps: Vec<String>) -> Result<Routine> {
        self.inner.keep_routine(name, &steps)
    }

    pub fn delete_routine(&self, name: &str) -> Result<()> {
        ensure!(self.inner.routines.lock().delete(name)?, "there is no routine with that name");
        self.inner.emit_knowledge();
        Ok(())
    }
}

impl Inner {
    pub(super) fn keep_routine(&self, name: &str, steps: &[String]) -> Result<Routine> {
        {
            let apps = self.apps.read();
            ensure!(parse(name, &apps) == Intent::Chat, "\"{name}\" already means something to me; choose another name");
            for step in steps.iter().filter(|s| !s.trim().is_empty()) {
                let unclear = matches!(
                    parse(step, &apps),
                    Intent::Chat
                        | Intent::Yes
                        | Intent::No
                        | Intent::StopTalking
                        | Intent::UnknownTarget { .. }
                        | Intent::Teach { .. }
                        | Intent::Power(_)
                        | Intent::Remember(_)
                        | Intent::Forget(_)
                );
                ensure!(!unclear, "I cannot use the step \"{step}\"; give a direct command such as \"open chrome\" or \"volume 30\"");
            }
        }
        let routine = self.routines.lock().save(name, steps)?;
        self.emit_knowledge();
        Ok(routine)
    }

    pub(super) async fn run_routine(self: &Arc<Self>, routine: Routine) -> String {
        let mut failed = Vec::new();
        for step in &routine.steps {
            let intent = parse(step, &self.apps.read());
            match self.act(intent).await {
                Ok(Outcome::Done(_)) => {}
                Ok(_) => failed.push(step.clone()),
                Err(e) => failed.push(format!("{step} ({e:#})")),
            }
        }
        self.by_learning.store(true, Ordering::SeqCst);
        let (name, count) = (&routine.name, routine.steps.len());
        if failed.is_empty() {
            tell!("सर, {name} हो गया, {count} काम किए।", "Sir, {name} ho gaya, {count} kaam kiye.", "Sir, {name} is done, {count} steps.")
        } else {
            let list = failed.join("; ");
            tell!("सर, {name} में यह नहीं हुआ: {list}", "Sir, {name} mein yeh nahi hua: {list}", "Sir, in {name} this did not work: {list}")
        }
    }

    pub(super) fn tally(&self) {
        let ai = self.brain.take_requests();
        let learned = self.by_learning.swap(false, Ordering::SeqCst);
        let day = today();
        let mut meter = self.meter.lock();
        if ai > 0 {
            meter.count(Kind::Ai, ai, &day);
        } else {
            meter.count(Kind::OnPc, 1, &day);
            meter.count(Kind::Learned, u64::from(learned), &day);
        }
    }

    fn announce(&self, text: String) {
        if self.gaming.load(Ordering::SeqCst) {
            return;
        }
        self.push(Speaker::Assistant, text.clone(), Some(Source::Device), Vec::new(), false);
        if self.settings.read().voice_output && *self.state.lock() == State::Idle {
            self.speak(&text);
        }
    }

    pub(super) async fn look_around(self: &Arc<Self>, tick: u64) {
        if !self.settings.read().notices || self.gaming.load(Ordering::SeqCst) {
            return;
        }
        let (percent, charging) = system::battery();
        let power = self.battery.lock().check(percent, charging);
        match power {
            Some(Power::VeryLow(p)) => self.announce(tell!(
                "सर, बैटरी सिर्फ़ {p}% बची है, अभी चार्जर लगा दीजिए।",
                "Sir, battery sirf {p}% bachi hai, abhi charger laga dijiye.",
                "Sir, the battery is down to {p}%. Please plug in the charger now."
            )),
            Some(Power::Low(p)) => self.announce(tell!(
                "सर, बैटरी {p}% रह गई है, चार्जर लगा लीजिए।",
                "Sir, battery {p}% reh gayi hai, charger laga lijiye.",
                "Sir, the battery is at {p}%. Time to plug in the charger."
            )),
            None => {}
        }
        if !tick.is_multiple_of(DOWNLOADS_EVERY) {
            return;
        }
        let Ok(files) = self.blocking(|_| Ok(system::downloads_folder().map(|f| notices::listing(&f)).unwrap_or_default())).await else {
            return;
        };
        let arrived = self.arrivals.lock().check(files);
        match arrived {
            Some(Arrived::Files(names)) => {
                let list = names.join(", ");
                self.announce(tell!(
                    "सर, डाउनलोड पूरा हो गया: {list}",
                    "Sir, download poora ho gaya: {list}",
                    "Sir, the download has finished: {list}"
                ));
            }
            Some(Arrived::Many(count)) => self.announce(tell!(
                "सर, Downloads में {count} नई फ़ाइलें आ गई हैं।",
                "Sir, Downloads mein {count} nayi files aa gayi hain.",
                "Sir, {count} new files have arrived in Downloads."
            )),
            None => {}
        }
    }
}
