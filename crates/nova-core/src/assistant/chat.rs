use std::sync::Arc;
use std::sync::LazyLock;
use std::sync::atomic::Ordering;
use std::time::Instant;

use chrono::Local;
use parking_lot::Mutex;
use regex::Regex;
use tokio::sync::mpsc::unbounded_channel;

use super::actions::Outcome;
use super::tools::Tools;
use super::{Asked, Inner, Talk};
use crate::embed::Embedder;
use crate::events::{Event, Source, Speaker, State};
use crate::habits;
use crate::knowledge::{Found, Knowledge};
use crate::lang::{self, pick};
use crate::llm::{Backend, Delta, LlmError, Message, Role};
use crate::nlu::text::tokenize;
use crate::nlu::{Intent, parse};
use crate::pilot::Job;
use crate::prompt;
use crate::tell;
use crate::web::Hit;

enum Said {
    Say(String),
    Aloud,
}

const HISTORY: usize = 24;
const HISTORY_CHARS: usize = 4000;
const FILE_CHARS: usize = 24_000;
const RELEVANT: f32 = 0.25;

static PERSONAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(my|mine|mera|meri|mere|hamara|hamari|hamare|apna|apni|apne)\b|मेर[ािीे]|हमार[ािीे]|अपन[ािीे]").expect("static pattern")
});

impl Inner {
    pub(super) async fn take_turn(this: &Arc<Self>, said: String, from: Asked) {
        let reply_in = this.settings.read().reply_in.for_message(&said);
        let text = lang::in_english_letters(&said).unwrap_or_else(|| said.clone());
        if this.redirect(&said, &text) {
            return;
        }
        this.turn_id.send_modify(|id| *id += 1);
        let mine = *this.turn_id.borrow();
        this.speaker.stop();
        let _turn = this.turn.lock().await;
        if *this.turn_id.borrow() != mine {
            return;
        }
        this.quiet.store(from == Asked::Phone, Ordering::SeqCst);
        this.talking_with.store(from == Asked::Voice, Ordering::SeqCst);
        this.push(Speaker::User, said, None, Vec::new(), false);
        this.set_state(State::Thinking);
        lang::set(reply_in);
        this.get_ready();

        *this.earlier_habit.lock() = this.last_habit.lock().take();
        if habits::denies(&text) {
            this.drop_habit();
        }
        let intent = parse(&text, &this.apps.read());
        if intent == Intent::StopTalking {
            this.set_state(State::Idle);
            return;
        }
        let mut cancelled = this.turn_id.subscribe();
        let routine = if intent == Intent::Chat { this.routines.lock().recall(&text) } else { None };
        let work = async {
            if let Some(routine) = routine {
                let text = this.run_routine(routine).await;
                this.push(Speaker::Assistant, text.clone(), Some(Source::Device), Vec::new(), false);
                return Said::Say(text);
            }
            match this.act(intent).await {
                Ok(Outcome::Done(answer)) => {
                    this.push(Speaker::Assistant, answer.text.clone(), Some(Source::Device), answer.files, false);
                    Said::Say(answer.text)
                }
                Ok(Outcome::Summarise { hit, text: body }) => {
                    let body: String = body.chars().take(FILE_CHARS).collect();
                    let request = format!("The user asked: \"{text}\". Give a short, clear summary of this file, then the key points.");
                    this.converse(mine, &text, Some(prompt::file(&hit.name, &body, &request))).await
                }
                Ok(Outcome::Chat) => match this.from_habit(mine, &text).await {
                    Some(said) => said,
                    None => match this.from_route(mine, &text).await {
                        Some(said) => said,
                        None => this.converse(mine, &text, None).await,
                    },
                },
                Err(e) => {
                    let text = tell!("सर, यह नहीं हो पाया: {e:#}", "Sir, yeh nahi ho paya: {e:#}", "Sir, that did not work: {e:#}");
                    this.push(Speaker::Assistant, text.clone(), Some(Source::Device), Vec::new(), false);
                    Said::Say(text)
                }
            }
        };
        let spoken = tokio::select! {
            spoken = work => spoken,
            _ = cancelled.wait_for(|id| *id != mine) => {
                this.close_streams();
                this.tally();
                return;
            }
        };
        this.tally();
        match spoken {
            Said::Say(text) => {
                this.set_state(State::Idle);
                this.say(&text);
            }
            Said::Aloud => {
                let mut now = this.state.lock();
                if *now != State::Speaking {
                    *now = State::Idle;
                    this.emit(Event::State { state: State::Idle });
                }
            }
        }
    }

    pub(super) fn drop_habit(&self) {
        if let Some(said) = self.earlier_habit.lock().take() {
            let habit = self.habits.lock().unlearn(&said);
            let route = self.routes.lock().unlearn(&said);
            if habit || route {
                tracing::info!(habit, route, "something learned was dropped after a correction");
            }
        }
    }

    async fn from_route(self: &Arc<Self>, turn: u64, text: &str) -> Option<Said> {
        if !self.settings.read().screen_control {
            return None;
        }
        let route = self.routes.lock().recall(text)?;
        let job = Job {
            task: route.task.clone(),
            guide: false,
            rules: self.settings.read().guardrails.clone(),
            route: Some(route),
            hint: Vec::new(),
        };
        let reply = self.use_screen(turn, job, text).await;
        self.by_learning.store(true, Ordering::SeqCst);
        self.push(Speaker::Assistant, reply.clone(), Some(Source::Device), Vec::new(), false);
        Some(Said::Say(reply))
    }

    async fn from_habit(self: &Arc<Self>, turn: u64, text: &str) -> Option<Said> {
        let habit = self.habits.lock().recall(text)?;
        let tools = Tools::new(self.clone(), turn, false);
        if let Err(error) = tools.run(&habit.tool, habit.args.clone()).await {
            tracing::info!(tool = %habit.tool, "a habit no longer works, asking the AI: {error:#}");
            self.habits.lock().unlearn(text);
            return None;
        }
        tracing::info!(tool = %habit.tool, "done from a habit, without the AI");
        self.by_learning.store(true, Ordering::SeqCst);
        *self.last_habit.lock() = Some(text.to_string());
        let word = |key: &str| habit.args[key].as_str().unwrap_or_default().to_string();
        let reply = match habit.tool.as_str() {
            "open_app" => tell!("जी सर, {} खुल रहा है।", "Ji Sir, {} khul raha hai.", "Sure Sir, opening {}.", word("name")),
            "play_music" => tell!("जी सर, \"{}\" लग रहा है।", "Ji Sir, \"{}\" lag raha hai.", "Sure Sir, playing \"{}\".", word("query")),
            _ => pick("जी सर, हो गया।", "Ji Sir, ho gaya.", "Done, Sir.").to_string(),
        };
        self.push(Speaker::Assistant, reply.clone(), Some(Source::Device), Vec::new(), false);
        Some(Said::Say(reply))
    }

    fn close_streams(&self) {
        let mut done = Vec::new();
        self.messages.lock().retain_mut(|m| {
            if m.streaming {
                m.streaming = false;
                if m.text.trim().is_empty() {
                    m.text = pick("रुक गया।", "Ruk gaya.", "Stopped.").into();
                }
                done.push(m.clone());
            }
            true
        });
        for message in done {
            self.emit(Event::Done { message });
        }
    }

    fn history(&self, replacement: Option<String>) -> Vec<Message> {
        let all = self.messages.lock();
        let recent = &all[all.len().saturating_sub(HISTORY)..];
        let mut out: Vec<Message> = Vec::new();
        for m in recent.iter().filter(|m| !m.streaming && !m.text.trim().is_empty()) {
            let role = if m.role == Speaker::User { Role::User } else { Role::Assistant };
            let content: String = m.text.chars().take(HISTORY_CHARS).collect();
            match out.last_mut() {
                Some(last) if last.role == role => {
                    last.content.push('\n');
                    last.content.push_str(&content);
                }
                None if role == Role::Assistant => {}
                _ => out.push(Message { role, content }),
            }
        }
        if let (Some(text), Some(last)) = (replacement, out.last_mut()) {
            last.content = text;
        }
        out
    }

    async fn context(self: &Arc<Self>, text: &str) -> (Vec<Found>, Vec<Hit>) {
        let q = text.to_string();
        let (found, class) = self
            .blocking(move |i| {
                let found = i.knowledge.lock().search(&q, 4);
                let router = i.router.read();
                let class = router.as_ref().and_then(|r| i.embedder.query(&q).ok().and_then(|v| r.classify(&v)));
                Ok((found, class))
            })
            .await
            .unwrap_or_default();
        let personal = PERSONAL.is_match(text);
        let confident = Knowledge::is_confident(text, &found);
        let asks = match class {
            Some(p) => p[2] > 0.5,
            None => text.contains('?') && tokenize(text).len() >= 3,
        };
        let notes: Vec<Found> =
            found.into_iter().filter(|f| personal || f.coverage >= 0.3 || f.cosine.is_some_and(|c| c >= RELEVANT)).take(3).collect();
        let ep = self.endpoints();
        let looks_up_itself = ep.gemini_key.is_some() && !ep.prefer_local;
        if looks_up_itself || !self.settings.read().web_search || personal || confident || !asks {
            return (notes, Vec::new());
        }
        self.set_state(State::Searching);
        let hits = self.web.search(text).await;
        self.set_state(State::Thinking);
        (notes, hits)
    }

    async fn converse(self: &Arc<Self>, turn: u64, text: &str, document: Option<String>) -> Said {
        let reading = document.is_some();
        let (notes, web) = if reading { Default::default() } else { self.context(text).await };
        let taught = self.knowledge.lock().memories();
        let system = prompt::system(Local::now(), &taught, &notes, &web);
        let history = self.history(document);
        let ep = self.endpoints();
        let id = self.push(Speaker::Assistant, String::new(), None, Vec::new(), true).id;
        let tools = Tools::new(self.clone(), turn, !web.is_empty());
        let host = (!reading).then_some(&tools as &dyn crate::llm::ToolHost);

        let (tx, mut rx) = unbounded_channel();
        let reply = async {
            let r = self.brain.reply(&ep, &system, &history, host, &tx).await;
            drop(tx);
            r
        };
        let aloud = Mutex::new(None::<Talk>);
        let show = async {
            let mut first = Some(Instant::now());
            loop {
                let d = tokio::select! {
                    d = rx.recv() => d,
                    () = tools.looks_something_up() => {
                        if self.talks() && aloud.lock().is_none() {
                            let talk = Talk::begin(self);
                            talk.give(self, pick("एक सेकंड सर, देखते हैं।", "Ek second Sir, dekhte hain.", "One second Sir, let me check."));
                            *aloud.lock() = Some(talk);
                        }
                        continue;
                    }
                };
                let Some(d) = d else { break };
                match d {
                    Delta::Text(text) => {
                        if let Some(started) = first.take() {
                            tracing::info!(ms = started.elapsed().as_millis() as u64, "first words");
                        }
                        self.edit(id, |m| m.text.push_str(&text));
                        if *self.state.lock() == State::Searching {
                            self.set_state(State::Thinking);
                        }
                        if self.talks() {
                            aloud.lock().get_or_insert_with(|| Talk::begin(self)).add(self, &text);
                        }
                        self.emit(Event::Delta { id, text });
                    }
                    Delta::Restart => {
                        if aloud.lock().take().is_some() {
                            self.speaker.stop();
                        }
                        self.edit(id, |m| m.text.clear());
                        self.emit(Event::Restart { id });
                    }
                }
            }
        };
        let talk = async { tokio::join!(reply, show).0 };
        let started = Instant::now();
        let result = tokio::select! {
            result = talk => result,
            mut job = tools.screen_job() => {
                job.hint = self.routes.lock().alike(text).map(|route| route.lines()).unwrap_or_default();
                let text = self.use_screen(turn, job, text).await;
                self.close_screen_result(id, &text);
                return Said::Say(text);
            }
        };

        tracing::info!(ms = started.elapsed().as_millis() as u64, ok = result.is_ok(), "reply finished");
        let answered = result.is_ok();
        let used_web = !web.is_empty() || tools.used_web();
        if let ([(tool, args, true)], true) = (tools.calls().as_slice(), answered && !used_web && !reading)
            && self.habits.lock().learn(text, tool, args)
        {
            *self.last_habit.lock() = Some(text.to_string());
        }
        let (text, source) = match result {
            Ok((text, backend)) => {
                let source = match backend {
                    _ if used_web => Source::Web,
                    Backend::Ollama => Source::Local,
                    Backend::Gemini => Source::Cloud,
                };
                (text.trim().to_string(), source)
            }
            Err(errors) if tools.acted() => {
                let why = self.explain(&errors);
                let text = tell!(
                    "सर, काम हो गया है, पर जवाब पूरा नहीं आ पाया। {why}",
                    "Sir, kaam ho gaya hai, par jawab poora nahi aa paya. {why}",
                    "Sir, the work is done, but the answer did not come through fully. {why}"
                );
                (text, Source::Device)
            }
            Err(errors) => (self.explain(&errors), Source::Device),
        };
        let files = tools.files();
        let mut finished = None;
        self.edit(id, |m| {
            m.text = text.clone();
            m.source = Some(source);
            m.files = files;
            m.streaming = false;
            finished = Some(m.clone());
        });
        if let Some(message) = finished {
            self.emit(Event::Done { message });
        }
        match aloud.into_inner() {
            Some(talk) if answered => {
                talk.finish(self);
                Said::Aloud
            }
            _ => Said::Say(text),
        }
    }

    pub(super) fn edit(&self, id: u64, f: impl FnOnce(&mut crate::events::ChatMessage)) {
        if let Some(m) = self.messages.lock().iter_mut().rev().find(|m| m.id == id) {
            f(m);
        }
    }

    fn explain(&self, errors: &[(Backend, LlmError)]) -> String {
        let gemini = errors.iter().find(|(b, _)| *b == Backend::Gemini).map(|(_, e)| e);
        match gemini {
            Some(LlmError::Auth) if self.key.read().is_none() => pick(
                "सर, इसका जवाब देने के लिए AI चाहिए। Settings में Gemini API key डाल दीजिए, या Ollama चला लीजिए। फ़ाइलें, वॉल्यूम, ब्राइटनेस और ऐप जैसे काम बिना इसके भी चलते हैं।",
                "Sir, iska jawab dene ke liye AI chahiye. Settings mein Gemini API key daal dijiye, ya Ollama chala lijiye. \
                 Files, volume, brightness aur apps jaise kaam bina iske bhi chalte hain.",
                "Sir, I need AI to answer this. Add a Gemini API key in Settings, or start Ollama. Files, volume, brightness and apps work without it.",
            )
            .into(),
            Some(e) => trouble(e),
            None => pick("सर, AI से जवाब नहीं मिला।", "Sir, AI se jawab nahi mila.", "Sir, the AI gave no answer.").into(),
        }
    }
}

pub(crate) fn trouble(error: &LlmError) -> String {
    match error {
        LlmError::Auth => pick(
            "सर, Gemini ने API key रिजेक्ट कर दी। Settings में key चेक कर लीजिए।",
            "Sir, Gemini ne API key reject kar di. Settings mein key check kar lijiye.",
            "Sir, Gemini rejected the API key. Please check it in Settings.",
        )
        .into(),
        LlmError::RateLimited => pick(
            "सर, Gemini की लिमिट पूरी हो गई है। थोड़ी देर बाद ट्राई करते हैं।",
            "Sir, Gemini ki limit poori ho gayi hai. Thodi der baad try karte hain.",
            "Sir, the Gemini limit is used up. Let us try again in a while.",
        )
        .into(),
        LlmError::Unreachable | LlmError::Timeout | LlmError::Dropped => pick(
            "सर, Gemini तक बात नहीं पहुँची। इंटरनेट कनेक्शन चेक कर लीजिए।",
            "Sir, Gemini tak baat nahi pahunchi. Internet connection check kar lijiye.",
            "Sir, I could not reach Gemini. Please check the internet connection.",
        )
        .into(),
        LlmError::Blocked(_) => pick(
            "सर, Gemini ने इसका जवाब देने से मना कर दिया।",
            "Sir, Gemini ne iska jawab dene se mana kar diya.",
            "Sir, Gemini refused to answer this.",
        )
        .into(),
        e => tell!("सर, AI से जवाब नहीं मिला: {e}।", "Sir, AI se jawab nahi mila: {e}.", "Sir, the AI gave no answer: {e}."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn personal_questions_are_recognised_in_both_scripts() {
        for q in ["what is my blood group", "meri gaadi ka number", "मेरी कार कौन सी है", "Mera manager kaun hai"]
        {
            assert!(PERSONAL.is_match(q), "{q}");
        }
        for q in ["who won the match", "myanmar ki rajdhani", "भारत की राजधानी"] {
            assert!(!PERSONAL.is_match(q), "{q}");
        }
    }
}
