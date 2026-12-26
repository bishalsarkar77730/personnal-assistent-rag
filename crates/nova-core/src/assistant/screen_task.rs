use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tokio::sync::oneshot;

use super::{Ask, Inner, Pending};
use crate::desk::Interrupt;
use crate::events::{ConfirmView, ControlStatus, ControlView, Event, Source, Speaker, State};
use crate::lang::pick;
use crate::nlu::{Intent, parse};
use crate::persona::me;
use crate::pilot::{self, Crew, Finish, Job};
use crate::routes::Route;
use crate::screen::Desktop;
use crate::tell;

const ANSWER_WITHIN: Duration = Duration::from_secs(110);
fn consent() -> String {
    tell!(
        "सर, इस काम के लिए मैं स्क्रीन {} और माउस-कीबोर्ड {}। स्क्रीन पर जो दिख रहा है वह Gemini को जाएगा, इसलिए private windows बंद कर दीजिए। शुरू करूँ?",
        "Sir, is kaam ke liye main screen {} aur mouse-keyboard {}. Screen par jo dikh raha hai woh Gemini ko jaayega, isliye private windows band kar dijiye. Shuru karoon?",
        "Sir, for this I will look at the screen{} and use the mouse and keyboard{}. What is on the screen goes to Gemini, so please close private windows. Shall I start?",
        pick(me("देखूँगा", "देखूँगी"), me("dekhunga", "dekhungi"), ""),
        pick(me("चलाऊँगा", "चलाऊँगी"), me("chalaunga", "chalaungi"), "")
    )
}

struct Shown<'a>(&'a Inner);

impl Drop for Shown<'_> {
    fn drop(&mut self) {
        self.0.orders.lock().clear();
        *self.0.control.lock() = None;
        self.0.emit(Event::Control { control: None });
    }
}

struct OpenQuestion<'a>(&'a Inner);

impl Drop for OpenQuestion<'_> {
    fn drop(&mut self) {
        self.0.pending.lock().take_if(|p| matches!(p.ask, Ask::Reply { .. }));
        self.0.emit(Event::Confirm { confirm: None });
    }
}

struct Watcher<'a> {
    inner: &'a Inner,
    turn: u64,
    learned: parking_lot::Mutex<Option<Route>>,
}

impl Crew for Watcher<'_> {
    fn show(&self, view: ControlView) {
        self.inner.set_state(if view.status == ControlStatus::Asking { State::Listening } else { State::Thinking });
        *self.inner.control.lock() = Some(view.clone());
        self.inner.emit(Event::Control { control: Some(view) });
    }

    fn ask<'a>(&'a self, question: String) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(self.inner.ask(question))
    }

    fn instruction(&self) -> Option<String> {
        self.inner.orders.lock().pop_front()
    }

    fn cancelled(&self) -> bool {
        *self.inner.turn_id.borrow() != self.turn
    }

    fn learned(&self, route: Route) {
        *self.learned.lock() = Some(route);
    }
}

impl Inner {
    async fn ask(&self, question: String) -> bool {
        let (reply, answer) = oneshot::channel();
        *self.pending.lock() = Some(Pending { ask: Ask::Reply { text: question.clone(), reply }, asked: Instant::now() });
        let _open = OpenQuestion(self);
        self.emit(Event::Confirm { confirm: Some(ConfirmView { text: question.clone() }) });
        self.say(&question);
        matches!(tokio::time::timeout(ANSWER_WITHIN, answer).await, Ok(Ok(true)))
    }

    pub(super) fn redirect(&self, said: &str, text: &str) -> bool {
        if self.control.lock().is_none() {
            return false;
        }
        self.push(Speaker::User, said.to_string(), None, Vec::new(), false);
        let intent = parse(text, &self.apps.read());
        let waiting = self.pending.lock().take_if(|p| matches!(p.ask, Ask::Reply { .. }));
        if let Some(Pending { ask: Ask::Reply { reply, .. }, .. }) = waiting {
            self.speaker.stop();
            let _ = reply.send(intent == Intent::Yes);
            if matches!(intent, Intent::Yes | Intent::No) {
                return true;
            }
        }
        if matches!(intent, Intent::No | Intent::StopTalking | Intent::Pause) {
            self.cancel();
            return true;
        }
        self.orders.lock().push_back(text.to_string());
        true
    }

    pub(super) async fn use_screen(self: &Arc<Self>, turn: u64, job: Job, said: &str) -> String {
        let shown = Shown(self);
        let watcher = Watcher { inner: self, turn, learned: parking_lot::Mutex::default() };
        let replayed = job.route.is_some();
        let opening =
            ControlView { task: job.task.clone(), step: String::new(), status: ControlStatus::Asking, guide: job.guide, marks: Vec::new() };
        if !self.settings.read().screen_control {
            watcher.show(ControlView { step: consent(), ..opening.clone() });
            if !self.ask(consent()).await {
                return pick(
                    "ठीक है सर, स्क्रीन को हाथ नहीं लगाया।",
                    "Theek hai Sir, screen ko haath nahi lagaya.",
                    "All right Sir, I have not touched the screen.",
                )
                .into();
            }
            let mut settings = self.settings.read().clone();
            settings.screen_control = true;
            if let Err(e) = settings.save(&self.paths.settings()) {
                tracing::warn!(error = %e, "consent not saved");
            }
            *self.settings.write() = settings;
            self.emit_settings();
        }
        watcher.show(ControlView { status: ControlStatus::Looking, ..opening });
        let desk = match self.blocking(|_| Desktop::start()).await {
            Ok(desk) => Arc::new(desk),
            Err(e) => {
                return tell!(
                    "सर, स्क्रीन कंट्रोल शुरू नहीं हुआ: {e:#}",
                    "Sir, screen control shuru nahi hua: {e:#}",
                    "Sir, screen control did not start: {e:#}"
                );
            }
        };
        let finish = pilot::run(&self.brain, &self.endpoints(), job, desk, &watcher).await;
        tracing::info!(result = finish_name(&finish), replayed, "screen task ended");
        let learned = watcher.learned.lock().take();
        match (&finish, learned) {
            (Finish::Done(_), Some(route)) => {
                if self.routes.lock().learn(said, route) {
                    tracing::info!("the way this screen task was done is kept for next time");
                    *self.last_habit.lock() = Some(said.to_string());
                }
            }
            (Finish::Done(_), None) if replayed => *self.last_habit.lock() = Some(said.to_string()),
            (Finish::Failed(_), _) if replayed => drop(self.routes.lock().unlearn(said)),
            _ => {}
        }
        drop(shown);
        match finish {
            Finish::Done(text) => text,
            Finish::Stopped(Interrupt::Escape) => pick(
                me("ठीक है सर, रुक गया।", "ठीक है सर, रुक गई।"),
                me("Theek hai Sir, ruk gaya.", "Theek hai Sir, ruk gayi."),
                "All right Sir, I stopped.",
            )
            .into(),
            Finish::Stopped(Interrupt::Mouse) => pick(
                me("सर, आपने माउस हिलाया, इसलिए मैं रुक गया। अब आप संभालिए।", "सर, आपने माउस हिलाया, इसलिए मैं रुक गई। अब आप संभालिए।"),
                me(
                    "Sir, aapne mouse hilaya, isliye main ruk gaya. Ab aap sambhaliye.",
                    "Sir, aapne mouse hilaya, isliye main ruk gayi. Ab aap sambhaliye.",
                ),
                "Sir, you moved the mouse, so I stopped. It is all yours.",
            )
            .into(),
            Finish::Failed(why) => {
                tell!("सर, यह काम पूरा नहीं हो पाया: {why}", "Sir, yeh kaam poora nahi ho paya: {why}", "Sir, I could not finish this: {why}")
            }
            Finish::Declined(text) => text,
        }
    }

    pub(super) fn close_screen_result(&self, id: u64, text: &str) {
        self.edit(id, |m| {
            m.text = text.to_string();
            m.source = Some(Source::Device);
            m.streaming = false;
        });
        let done = self.messages.lock().iter().rev().find(|m| m.id == id).cloned();
        if let Some(message) = done {
            self.emit(Event::Done { message });
        }
    }
}

fn finish_name(finish: &Finish) -> &'static str {
    match finish {
        Finish::Done(_) => "done",
        Finish::Stopped(_) => "stopped",
        Finish::Failed(_) => "failed",
        Finish::Declined(_) => "declined",
    }
}
