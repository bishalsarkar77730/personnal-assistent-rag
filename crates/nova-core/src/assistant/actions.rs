use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, ensure};
use chrono::{DateTime, Datelike, Local, Timelike};

use super::{Answer, Ask, Inner, Pending};
use crate::browsers;
use crate::events::{ConfirmView, Event, State};
use crate::files::{self, FileHit};
use crate::guard;
use crate::guard::Rule;
use crate::lang::{self, Lang, pick};
use crate::nlu::apps::{App, BROWSER, Launch, MUSIC};
use crate::nlu::text::fold;
use crate::nlu::{FileQuery, Intent, PowerAction};
use crate::persona::me;
use crate::system::{self, Closed, MediaKey};
use crate::tell;
use crate::weather;
use crate::web::{google_url, youtube_search_url};

const CONFIRM_WINDOW: Duration = Duration::from_secs(60);
const MAX_FILES: usize = 8;
const OWN_WINDOW: &str = "nova";

pub(super) enum Outcome {
    Done(Answer),
    Summarise { hit: FileHit, text: String },
    Chat,
}

enum Level {
    Volume,
    Brightness,
}

impl From<Answer> for Outcome {
    fn from(a: Answer) -> Self {
        Self::Done(a)
    }
}

fn blocked() -> &'static str {
    pick(
        "सर, आपकी guardrails में यह काम बंद है। Settings में बदल सकते हैं।",
        "Sir, aapke guardrails mein yeh kaam band hai. Settings mein badal sakte hain.",
        "Sir, your guardrails do not allow this. You can change that in Settings.",
    )
}

pub(super) fn confirm_text(a: PowerAction) -> &'static str {
    match a {
        PowerAction::Shutdown => pick(
            "सर, PC शट डाउन कर दूँ? खुले हुए काम पहले save कर लीजिए।",
            "Sir, PC shut down kar doon? Khule hue kaam pehle save kar lijiye.",
            "Sir, shall I shut down the PC? Please save your open work first.",
        ),
        PowerAction::Restart => pick(
            "सर, PC रीस्टार्ट कर दूँ? खुले हुए काम पहले save कर लीजिए।",
            "Sir, PC restart kar doon? Khule hue kaam pehle save kar lijiye.",
            "Sir, shall I restart the PC? Please save your open work first.",
        ),
        PowerAction::Sleep => pick("सर, PC को स्लीप में डाल दूँ?", "Sir, PC ko sleep mein daal doon?", "Sir, shall I put the PC to sleep?"),
    }
}

pub(super) fn close_text(app: &App) -> String {
    tell!("सर, {} बंद कर दूँ?", "Sir, {} band kar doon?", "Sir, shall I close {}?", app.id)
}

pub(super) fn screenshot_text(hit: &FileHit) -> String {
    tell!("सर, स्क्रीनशॉट ले लिया: {}", "Sir, screenshot le liya: {}", "Sir, screenshot saved: {}", hit.name)
}

fn going() -> &'static str {
    pick(me("रहा", "रही"), me("raha", "rahi"), "")
}

fn can() -> &'static str {
    pick(me("सकता", "सकती"), me("sakta", "sakti"), "")
}

fn no_file(label: &str) -> String {
    tell!("सर, \"{label}\" फ़ाइल नहीं मिली।", "Sir, \"{label}\" file nahi mili.", "Sir, I could not find the file \"{label}\".")
}

fn day(now: &DateTime<Local>) -> String {
    const DAYS: [&str; 7] = ["सोमवार", "मंगलवार", "बुधवार", "गुरुवार", "शुक्रवार", "शनिवार", "रविवार"];
    const MONTHS: [&str; 12] = ["जनवरी", "फ़रवरी", "मार्च", "अप्रैल", "मई", "जून", "जुलाई", "अगस्त", "सितंबर", "अक्टूबर", "नवंबर", "दिसंबर"];
    if lang::current() != Lang::Hindi {
        return now.format("%A, %-d %B %Y").to_string();
    }
    let (day, month) = (DAYS[now.weekday().num_days_from_monday() as usize], MONTHS[now.month0() as usize]);
    format!("{day}, {} {month} {}", now.day(), now.year())
}

fn clock(now: &DateTime<Local>) -> String {
    if lang::current() != Lang::Hindi {
        return now.format("%-I:%M %p").to_string();
    }
    let part = match now.hour() {
        4..=11 => "सुबह",
        12..=15 => "दोपहर",
        16..=19 => "शाम",
        _ => "रात",
    };
    let (_, hour) = now.hour12();
    match now.minute() {
        0 => format!("{part} के {hour} बजे"),
        minute => format!("{part} के {hour} बजकर {minute} मिनट"),
    }
}

pub(super) fn duration(secs: u64) -> String {
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let units = [
        pick("घंटे", "ghante", if h == 1 { "hour" } else { "hours" }),
        pick("मिनट", "minute", if m == 1 { "minute" } else { "minutes" }),
        pick("सेकंड", "second", if s == 1 { "second" } else { "seconds" }),
    ];
    [(h, units[0]), (m, units[1]), (s, units[2])]
        .iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, unit)| format!("{n} {unit}"))
        .collect::<Vec<_>>()
        .join(" ")
}

impl Inner {
    pub(super) async fn act(self: &Arc<Self>, intent: Intent) -> Result<Outcome> {
        let now = Local::now();
        let waiting = self.pending.lock().take().filter(|p| p.asked.elapsed() < CONFIRM_WINDOW);
        if waiting.is_some() {
            self.emit(Event::Confirm { confirm: None });
        }

        let text: Answer = match intent {
            Intent::Chat => return Ok(Outcome::Chat),
            Intent::Yes => match waiting {
                Some(Pending { ask: Ask::Power(action), .. }) => self.power(action).await?,
                Some(Pending { ask: Ask::Close(app), .. }) => self.close_app(app).await?,
                _ => return Ok(Outcome::Chat),
            },
            Intent::No => match waiting {
                Some(_) => pick(
                    me("ठीक है सर, रहने देता हूँ।", "ठीक है सर, रहने देती हूँ।"),
                    me("Theek hai Sir, rehne deta hoon.", "Theek hai Sir, rehne deti hoon."),
                    "All right Sir, I will leave it.",
                )
                .into(),
                None => return Ok(Outcome::Chat),
            },
            Intent::Power(action) if self.settings.read().guardrails.power == Rule::Block => {
                tracing::info!(?action, "blocked by guardrails");
                blocked().into()
            }
            Intent::Power(action) if self.settings.read().guardrails.power == Rule::Allow => self.power(action).await?,
            Intent::Power(action) => {
                *self.pending.lock() = Some(Pending { ask: Ask::Power(action), asked: Instant::now() });
                self.emit(Event::Confirm { confirm: Some(ConfirmView { text: confirm_text(action).into() }) });
                confirm_text(action).into()
            }

            Intent::Time => tell!("सर, अभी {} हुए हैं।", "Sir, abhi {} baj rahe hain.", "Sir, it is {}.", clock(&now)).into(),
            Intent::Date => tell!("सर, आज {} है।", "Sir, aaj {} hai.", "Sir, today is {}.", day(&now)).into(),
            Intent::DateTime => tell!(
                "सर, आज {} है और अभी {} हुए हैं।",
                "Sir, aaj {} hai aur abhi {} baj rahe hain.",
                "Sir, today is {} and it is {}.",
                day(&now),
                clock(&now)
            )
            .into(),
            Intent::Calculate { expression, result } => format!("{expression} = {result}").into(),

            Intent::Open(app) => {
                let name = app.id.clone();
                let opened = self
                    .open_app(app)
                    .await
                    .map_err(|e| anyhow!(tell!("{name} नहीं खुला: {e:#}", "{name} nahi khula: {e:#}", "{name} did not open: {e:#}")))?;
                tell!("सर, {opened} खोल दिया।", "Sir, {opened} khol diya.", "Sir, {opened} is open.").into()
            }
            Intent::Close(app) => self.want_closed(app).await?,
            Intent::UnknownTarget { name } => {
                let q = FileQuery { words: name.clone(), kind: None, newest: false };
                let hits = self.find_files(q).await?;
                if hits.is_empty() {
                    tell!(
                        "सर, \"{name}\" नाम का ऐप या फ़ाइल मुझे नहीं मिली।",
                        "Sir, \"{name}\" naam ka app ya file mujhe nahi mila.",
                        "Sir, I could not find an app or file called \"{name}\"."
                    )
                    .into()
                } else {
                    Answer {
                        text: tell!(
                            "सर, \"{name}\" ऐप नहीं मिला, पर ये फ़ाइलें मिली हैं। नंबर बोलिए तो खोल दूँ।",
                            "Sir, \"{name}\" app nahi mila, par yeh files mili hain. Number boliye to khol doon.",
                            "Sir, there is no app called \"{name}\", but I found these files. Say a number and I will open it."
                        ),
                        files: hits,
                    }
                }
            }

            Intent::FindFile(q) => {
                let label = q.words.clone();
                let hits = self.find_files(q).await?;
                match hits.len() {
                    0 if label.is_empty() => {
                        pick("सर, ऐसी कोई फ़ाइल नहीं मिली।", "Sir, aisi koi file nahi mili.", "Sir, I found no such file.").into()
                    }
                    0 => tell!(
                        "सर, \"{label}\" की कोई फ़ाइल नहीं मिली।",
                        "Sir, \"{label}\" ki koi file nahi mili.",
                        "Sir, I found no file for \"{label}\"."
                    )
                    .into(),
                    1 => Answer {
                        text: tell!("सर, यह मिली: {}", "Sir, yeh mili: {}", "Sir, I found this: {}", hits[0].name), files: hits
                    },
                    n => Answer {
                        text: tell!(
                            "सर, {n} फ़ाइलें मिली हैं। नंबर बोलिए तो खोल दूँ।",
                            "Sir, {n} files mili hain. Number boliye to khol doon.",
                            "Sir, I found {n} files. Say a number and I will open it."
                        ),
                        files: hits,
                    },
                }
            }
            Intent::OpenFile(q) => {
                let newest = q.newest;
                let label = q.words.clone();
                let hits = self.find_files(q).await?;
                match hits.as_slice() {
                    [] => no_file(&label).into(),
                    [only] => self.open_hit(only.clone()).await?,
                    [first, ..] if newest => self.open_hit(first.clone()).await?,
                    many => Answer {
                        text: tell!(
                            "सर, {} फ़ाइलें मिली हैं। कौन सी खोलूँ? नंबर बोलिए।",
                            "Sir, {} files mili hain. Kaun si kholoon? Number boliye.",
                            "Sir, I found {} files. Which one shall I open? Say its number.",
                            many.len()
                        ),
                        files: hits,
                    },
                }
            }
            Intent::OpenResult(n) => {
                let hit = n.checked_sub(1).and_then(|n| self.results.lock().get(n).cloned());
                match hit {
                    Some(hit) => self.open_hit(hit).await?,
                    None => pick(
                        "सर, लिस्ट में उस नंबर की कोई फ़ाइल नहीं है।",
                        "Sir, list mein us number ki koi file nahi hai.",
                        "Sir, there is no file with that number in the list.",
                    )
                    .into(),
                }
            }
            Intent::ReadFile(q) => {
                let label = q.words.clone();
                let hits = self.find_files(q).await?;
                let Some(hit) = hits.first().cloned() else {
                    return Ok(Answer::from(no_file(&label)).into());
                };
                let path = hit.path.clone();
                let text = self.blocking(move |_| files::read_text(Path::new(&path))).await.map_err(|e| {
                    let name = &hit.name;
                    anyhow!(tell!(
                        "{name} पढ़ नहीं {}: {e:#}",
                        "{name} padh nahi {}: {e:#}",
                        "{name} could not be read{}: {e:#}",
                        pick(me("पाया", "पाई"), me("paya", "payi"), "")
                    ))
                })?;
                return Ok(Outcome::Summarise { hit, text });
            }

            Intent::VolumeUp => self.level(Level::Volume, || system::step_volume(true)).await?,
            Intent::VolumeDown => self.level(Level::Volume, || system::step_volume(false)).await?,
            Intent::SetVolume(v) => self.level(Level::Volume, move || system::set_volume(v)).await?,
            Intent::Mute => if self.blocking(|_| system::toggle_mute()).await? {
                pick("सर, म्यूट कर दिया।", "Sir, mute kar diya.", "Sir, the sound is muted.")
            } else {
                pick("सर, अनम्यूट कर दिया।", "Sir, unmute kar diya.", "Sir, the sound is back on.")
            }
            .into(),
            Intent::BrightnessUp => self.level(Level::Brightness, || system::step_brightness(true)).await?,
            Intent::BrightnessDown => self.level(Level::Brightness, || system::step_brightness(false)).await?,
            Intent::SetBrightness(v) => self.level(Level::Brightness, move || system::set_brightness(v)).await?,
            Intent::Screenshot => {
                let path = self.blocking(|_| system::screenshot()).await?;
                let hit = files::describe(&path)?;
                let text = screenshot_text(&hit);
                *self.results.lock() = vec![hit.clone()];
                Answer { text, files: vec![hit] }
            }
            Intent::Lock => {
                self.blocking(|_| system::lock()).await?;
                pick("सर, PC लॉक कर दिया।", "Sir, PC lock kar diya.", "Sir, the PC is locked.").into()
            }
            Intent::ShowDesktop => {
                self.blocking(|_| system::show_desktop()).await?;
                pick("सर, डेस्कटॉप सामने है।", "Sir, desktop saamne hai.", "Sir, here is the desktop.").into()
            }
            Intent::SystemStatus => self.status_text().into(),

            Intent::Remember(fact) => {
                let f = fact.clone();
                let n = self.blocking(move |i| i.knowledge.lock().remember(&f)).await?;
                self.emit_knowledge();
                tell!(
                    "सर, याद रख लिया: \"{fact}\"। अब कुल {n} बातें याद हैं।",
                    "Sir, yaad rakh liya: \"{fact}\". Ab kul {n} baatein yaad hain.",
                    "Sir, I will remember: \"{fact}\". That makes {n} in all."
                )
                .into()
            }
            Intent::Teach { name, steps } => {
                let routine = self.keep_routine(&name, &steps)?;
                let (name, list) = (routine.name, routine.steps.join("; "));
                tell!(
                    "सर, सीख लिया। अब \"{name}\" बोलने पर यह करूँगा: {list}",
                    "Sir, seekh liya. Ab \"{name}\" bolne par yeh hoga: {list}",
                    "Sir, learned. When you say \"{name}\" I will do this: {list}"
                )
                .into()
            }
            Intent::Forget(about) => {
                let words = about.clone();
                let gone = self.blocking(move |i| i.knowledge.lock().forget(&words)).await?;
                self.emit_knowledge();
                self.drop_habit();
                match gone.as_slice() {
                    [] => tell!(
                        "सर, \"{about}\" के बारे में मुझे कुछ याद नहीं था।",
                        "Sir, \"{about}\" ke baare mein mujhe kuch yaad nahi tha.",
                        "Sir, I had nothing saved about \"{about}\"."
                    )
                    .into(),
                    gone => {
                        let list = gone.join("; ");
                        tell!("सर, यह भूल गया: {list}", "Sir, yeh bhool gaya: {list}", "Sir, I have forgotten this: {list}").into()
                    }
                }
            }
            Intent::Recall => {
                let all = self.knowledge.lock().memories();
                if all.is_empty() {
                    pick(
                        "सर, अभी तक कुछ याद रखने को नहीं कहा। बोलिए: \"याद रखो कि …\"",
                        "Sir, abhi tak kuch yaad rakhne ko nahi kaha. Boliye: \"yaad rakho ki …\"",
                        "Sir, you have not asked me to remember anything yet. Say: \"remember that …\"",
                    )
                    .into()
                } else {
                    let last: Vec<String> = all.iter().rev().take(10).map(|m| format!("- {m}")).collect();
                    tell!("सर, ये बातें याद हैं:\n{}", "Sir, yeh baatein yaad hain:\n{}", "Sir, I remember this:\n{}", last.join("\n")).into()
                }
            }
            Intent::Weather(place) => self.weather_text(place).await?.into(),

            Intent::Play(query) => {
                match &query {
                    None => {
                        let app = self.apps.read().named(MUSIC).cloned();
                        match app {
                            Some(app) => drop(self.open_app(app).await?),
                            None => self.visit("https://music.youtube.com".to_string()).await?,
                        }
                    }
                    Some(q) => {
                        self.set_state(State::Searching);
                        let url = self.web.song_url(q).await.unwrap_or_else(|| youtube_search_url(q));
                        self.play(url).await?;
                    }
                }
                match query {
                    Some(q) => tell!(
                        "सर, YouTube Music पर \"{q}\" लगा {} हूँ।",
                        "Sir, YouTube Music par \"{q}\" laga {} hoon.",
                        "Sir, playing \"{q}\" on YouTube Music{}.",
                        going()
                    )
                    .into(),
                    None => {
                        tell!("सर, YouTube Music खोल {} हूँ।", "Sir, YouTube Music khol {} hoon.", "Sir, opening YouTube Music{}.", going())
                            .into()
                    }
                }
            }
            Intent::Search(q) => {
                self.visit(google_url(&q)).await?;
                tell!("सर, \"{q}\" सर्च कर {} हूँ।", "Sir, \"{q}\" search kar {} hoon.", "Sir, searching for \"{q}\"{}.", going()).into()
            }
            Intent::Pause => self.media(MediaKey::PlayPause, pick("सर, रोक दिया।", "Sir, rok diya.", "Sir, paused.")).await?,
            Intent::Resume => self.media(MediaKey::PlayPause, pick("सर, चला दिया।", "Sir, chala diya.", "Sir, playing.")).await?,
            Intent::Next => self.media(MediaKey::Next, pick("सर, अगला गाना।", "Sir, agla track.", "Sir, next track.")).await?,
            Intent::Previous => {
                self.media(MediaKey::Previous, pick("सर, पिछला गाना।", "Sir, pichla track.", "Sir, previous track.")).await?
            }
            Intent::StopTalking => {
                self.speaker.stop();
                Answer::default()
            }
        };
        Ok(text.into())
    }

    async fn power(self: &Arc<Self>, action: PowerAction) -> Result<Answer> {
        self.blocking(move |_| system::power(action)).await?;
        Ok(match action {
            PowerAction::Shutdown => {
                tell!("ठीक है सर, शट डाउन कर {} हूँ।", "Theek hai Sir, shut down kar {} hoon.", "All right Sir, shutting down{}.", going())
            }
            PowerAction::Restart => {
                tell!("ठीक है सर, रीस्टार्ट कर {} हूँ।", "Theek hai Sir, restart kar {} hoon.", "All right Sir, restarting{}.", going())
            }
            PowerAction::Sleep => {
                tell!("ठीक है सर, स्लीप में डाल {} हूँ।", "Theek hai Sir, sleep mein daal {} hoon.", "All right Sir, going to sleep{}.", going())
            }
        }
        .into())
    }

    pub(super) async fn want_closed(self: &Arc<Self>, app: App) -> Result<Answer> {
        let app = self.real_app(app);
        let rule = self.settings.read().guardrails.close;
        Ok(match rule {
            Rule::Block => blocked().into(),
            Rule::Ask => {
                let text = close_text(&app);
                *self.pending.lock() = Some(Pending { ask: Ask::Close(app), asked: Instant::now() });
                self.emit(Event::Confirm { confirm: Some(ConfirmView { text: text.clone() }) });
                text.into()
            }
            _ => self.close_app(app).await?,
        })
    }

    async fn close_app(self: &Arc<Self>, app: App) -> Result<Answer> {
        let name = app.id.clone();
        Ok(match self.blocking(move |_| system::close(&app)).await? {
            Closed::Closed => tell!("सर, {name} बंद कर दिया।", "Sir, {name} band kar diya.", "Sir, {name} is closed."),
            Closed::NotRunning => tell!("सर, {name} खुला ही नहीं था।", "Sir, {name} khula hi nahi tha.", "Sir, {name} was not open."),
        }
        .into())
    }

    fn real_app(&self, app: App) -> App {
        if app.id != BROWSER {
            return app;
        }
        let chosen = self.settings.read().browser.clone();
        let name = match chosen.as_str() {
            "" => browsers::windows_default(),
            OWN_WINDOW => None,
            id => browsers::installed().into_iter().find(|b| b.id == id).map(|b| b.name).or_else(browsers::windows_default),
        };
        name.and_then(|n| self.apps.read().exact(&fold(&n)).cloned()).unwrap_or(app)
    }

    pub(super) async fn open_app(self: &Arc<Self>, app: App) -> Result<String> {
        let app = self.real_app(app);
        let name = app.id.clone();
        match app.launch {
            Launch::Url(url) => {
                ensure!(!guard::current().app(&app), "{name} is on your list of apps I may not touch");
                self.visit(url.into()).await?;
            }
            _ => self.blocking(move |_| system::launch(&app)).await?,
        }
        Ok(name)
    }

    pub(super) async fn play(self: &Arc<Self>, url: String) -> Result<bool> {
        let app = self.apps.read().named(MUSIC).cloned();
        if let Some(app) = app {
            let address = url.clone();
            if self.blocking(move |_| system::open_in_app(&app, &address)).await? {
                return Ok(true);
            }
        }
        self.visit(url).await?;
        Ok(false)
    }

    pub(super) async fn visit(self: &Arc<Self>, url: String) -> Result<()> {
        let chosen = self.settings.read().browser.clone();
        if chosen == OWN_WINDOW {
            self.emit(Event::Browse { url });
            return Ok(());
        }
        self.blocking(move |_| {
            if !chosen.is_empty() {
                match browsers::open(&chosen, &url) {
                    Ok(()) => return Ok(()),
                    Err(e) => tracing::warn!(error = %format!("{e:#}"), "chosen browser failed, using the Windows default"),
                }
            }
            system::open_url(&url)
        })
        .await
    }

    pub(super) async fn blocking<T: Send + 'static>(self: &Arc<Self>, f: impl FnOnce(&Self) -> Result<T> + Send + 'static) -> Result<T> {
        let i = self.clone();
        tokio::task::spawn_blocking(move || f(&i)).await?
    }

    async fn level(self: &Arc<Self>, what: Level, f: impl FnOnce() -> Result<u8> + Send + 'static) -> Result<Answer> {
        let v = self.blocking(move |_| f()).await?;
        let what = match what {
            Level::Volume => pick("वॉल्यूम", "volume", "volume"),
            Level::Brightness => pick("ब्राइटनेस", "brightness", "brightness"),
        };
        Ok(tell!("सर, {what} अब {v}% है।", "Sir, {what} ab {v}% hai.", "Sir, {what} is now {v}%.").into())
    }

    async fn media(self: &Arc<Self>, key: MediaKey, text: &str) -> Result<Answer> {
        self.blocking(move |_| system::media(key)).await?;
        Ok(text.into())
    }

    pub(super) async fn find_files(self: &Arc<Self>, q: FileQuery) -> Result<Vec<FileHit>> {
        self.set_state(State::Searching);
        let turn = *self.turn_id.borrow();
        let (hits, complete) = self
            .blocking(move |i| {
                let cancelled = || *i.turn_id.borrow() != turn || i.gaming.load(Ordering::SeqCst) && !i.visible.load(Ordering::SeqCst);
                Ok(files::find_with_coverage(&q, MAX_FILES, &cancelled))
            })
            .await?;
        ensure!(
            complete || !hits.is_empty(),
            tell!(
                "इतने समय में पूरा PC नहीं देख {}, अभी तक फ़ाइल नहीं मिली। दोबारा बोलिए, अगली बार सर्च तेज़ होती है",
                "itne time mein poora PC nahi dekh {}, abhi tak file nahi mili. Dobara boliye, agli baar search tez hoti hai",
                "there was no time to look through the whole PC and the file has not turned up{}. Ask again, the next search is faster",
                pick(me("पाया", "पाई"), me("paya", "payi"), "")
            )
        );
        *self.results.lock() = hits.clone();
        Ok(hits)
    }

    pub(super) async fn open_hit(self: &Arc<Self>, hit: FileHit) -> Result<Answer> {
        if !hit.can_open {
            return Ok(Answer {
                text: tell!(
                    "सर, {} एक प्रोग्राम या स्क्रिप्ट है, इसलिए मैं खुद नहीं खोल {}। फ़ोल्डर दिखा {} हूँ।",
                    "Sir, {} ek program ya script hai, isliye main khud nahi khol {}. Folder dikha {} hoon.",
                    "Sir, {} is a program or script, so I will not open it myself{}. I can show you its folder{}.",
                    hit.name,
                    can(),
                    can()
                ),
                files: vec![hit],
            });
        }
        let path = hit.path.clone();
        self.blocking(move |_| files::open(Path::new(&path))).await.map_err(|e| {
            let name = &hit.name;
            anyhow!(tell!("{name} नहीं खुली: {e:#}", "{name} nahi khuli: {e:#}", "{name} did not open: {e:#}"))
        })?;
        Ok(Answer { text: tell!("सर, {} खोल दी।", "Sir, {} khol di.", "Sir, {} is open.", hit.name), files: vec![hit] })
    }

    pub(super) fn status_text(&self) -> String {
        let s = self.status.lock().read();
        let battery = match s.battery {
            Some(b) if s.charging => {
                tell!("बैटरी {b}%, चार्ज हो रही है। ", "Battery {b}%, charge ho rahi hai. ", "the battery is at {b}% and charging. ")
            }
            Some(b) => tell!("बैटरी {b}%। ", "Battery {b}%. ", "the battery is at {b}%. "),
            None => String::new(),
        };
        tell!(
            "सर, {battery}CPU {:.0}%, RAM {:.0}% इस्तेमाल में, C drive पर {:.0} GB खाली। PC {} से चालू है।",
            "Sir, {battery}CPU {:.0}%, RAM {:.0}% use mein, C drive par {:.0} GB khaali. PC {} se chalu hai.",
            "Sir, {battery}CPU {:.0}%, memory {:.0}% in use, {:.0} GB free on C. The PC has been on for {}.",
            s.cpu,
            s.ram,
            s.disk_free_gb,
            duration(s.uptime_minutes.max(1) * 60)
        )
    }

    pub(super) async fn weather_text(&self, place: Option<String>) -> Result<String> {
        let city = self.settings.read().city.clone();
        let Some(place) = place.or_else(|| (!city.is_empty()).then_some(city)) else {
            return Ok(pick(
                "सर, किस शहर का मौसम? Settings में अपना शहर लिख देंगे तो हर बार बताना नहीं पड़ेगा।",
                "Sir, kis sheher ka mausam? Settings mein apna sheher likh denge to har baar batana nahi padega.",
                "Sir, the weather for which city? If you write your city in Settings, you will not have to say it every time.",
            )
            .into());
        };
        self.set_state(State::Searching);
        let w = weather::current(&self.http, &place).await?;
        Ok(tell!(
            "{} में अभी {:.0}°C है, महसूस {:.0}°C हो रहा है, {}। आज {:.0}° से {:.0}°, बारिश की संभावना {}%। कल {:.0}° से {:.0}°, बारिश {}%।",
            "{} mein abhi {:.0}°C hai (mehsoos {:.0}°C), {}. Aaj {:.0}° se {:.0}°, baarish ka chance {}%. Kal {:.0}° se {:.0}°, baarish {}%.",
            "{}: {:.0}°C now, feels like {:.0}°C, {}. Today {:.0}° to {:.0}°, chance of rain {}%. Tomorrow {:.0}° to {:.0}°, rain {}%.",
            w.place,
            w.temperature_c,
            w.feels_like_c,
            w.description,
            w.today_min_c,
            w.today_max_c,
            w.rain_chance,
            w.tomorrow_min_c,
            w.tomorrow_max_c,
            w.tomorrow_rain_chance
        ))
    }
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn replies_follow_the_language() {
        let at = Local.with_ymd_and_hms(2026, 12, 25, 21, 5, 0).unwrap();
        assert_eq!(clock(&at), "9:05 PM");
        assert_eq!(day(&at), "Friday, 25 December 2026");
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(duration(90), "1 minute 30 second");
        assert_eq!(duration(7200), "2 ghante");
    }
}
