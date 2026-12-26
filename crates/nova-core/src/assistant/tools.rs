use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use anyhow::{Result, anyhow, bail, ensure};
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::sync::Notify;

use super::Inner;
use crate::events::State;
use crate::files::FileHit;
use crate::llm::{ToolHost, ToolSpec};
use crate::nlu::apps::App;
use crate::nlu::text::tokenize;
use crate::nlu::{FileKind, FileQuery};
use crate::pilot::Job;
use crate::system::{self, MediaKey};
use crate::web::youtube_search_url;

const READ_ONLY: &[&str] = &["system_status", "weather", "web_search", "search_notes"];

const MOST_SEARCHES: usize = 2;

pub(super) struct Tools {
    inner: Arc<Inner>,
    turn: u64,
    web: AtomicBool,
    searches: AtomicUsize,
    acted: AtomicBool,
    calls: Mutex<Vec<(String, Value, bool)>>,
    screen: Mutex<Option<Job>>,
    screen_wanted: Notify,
    looking: Notify,
    files: Mutex<Vec<FileHit>>,
}

fn text<'a>(args: &'a Value, key: &str) -> Result<&'a str> {
    let v = args[key].as_str().map(str::trim).unwrap_or_default();
    ensure!(!v.is_empty() && v.chars().count() <= 500, "\"{key}\" is missing or too long");
    Ok(v)
}

fn kind(name: &str) -> Option<FileKind> {
    Some(match name {
        "pdf" => FileKind::Pdf,
        "image" => FileKind::Image,
        "video" => FileKind::Video,
        "audio" => FileKind::Audio,
        "document" => FileKind::Document,
        "spreadsheet" => FileKind::Spreadsheet,
        "presentation" => FileKind::Presentation,
        "archive" => FileKind::Archive,
        "code" => FileKind::Code,
        "folder" => FileKind::Folder,
        _ => return None,
    })
}

impl Tools {
    pub(super) fn new(inner: Arc<Inner>, turn: u64, web: bool) -> Self {
        Self {
            inner,
            turn,
            web: AtomicBool::new(web),
            searches: AtomicUsize::new(0),
            acted: AtomicBool::new(false),
            calls: Mutex::default(),
            screen: Mutex::default(),
            screen_wanted: Notify::new(),
            looking: Notify::new(),
            files: Mutex::default(),
        }
    }

    pub(super) async fn looks_something_up(&self) {
        self.looking.notified().await;
    }

    pub(super) fn used_web(&self) -> bool {
        self.web.load(Ordering::SeqCst)
    }

    pub(super) async fn screen_job(&self) -> Job {
        loop {
            let waiting = self.screen_wanted.notified();
            if let Some(job) = self.screen.lock().take() {
                return job;
            }
            waiting.await;
        }
    }

    pub(super) fn calls(&self) -> Vec<(String, Value, bool)> {
        self.calls.lock().clone()
    }

    pub(super) fn acted(&self) -> bool {
        self.acted.load(Ordering::SeqCst)
    }

    pub(super) fn files(&self) -> Vec<FileHit> {
        self.files.lock().clone()
    }

    pub(super) async fn run(&self, name: &str, args: Value) -> Result<Value> {
        let i = &self.inner;
        ensure!(*i.turn_id.borrow() == self.turn, "cancelled by the user");
        match name {
            "open_app" => {
                let wanted = text(&args, "name")?;
                let tokens = tokenize(wanted);
                let words: Vec<&str> = tokens.iter().map(|t| t.key.as_str()).collect();
                let app = i.apps.read().resolve(&words).cloned().ok_or_else(|| anyhow!("no app called \"{wanted}\" is installed"))?;
                let id = i.open_app(app).await?;
                Ok(json!({"opened": id}))
            }
            "close_app" => {
                let wanted = text(&args, "name")?;
                let tokens = tokenize(wanted);
                let words: Vec<&str> = tokens.iter().map(|t| t.key.as_str()).collect();
                let app = i.apps.read().resolve(&words).cloned().unwrap_or_else(|| App::running(wanted));
                let answer = i.want_closed(app).await?;
                Ok(json!({"result": answer.text}))
            }
            "find_files" => {
                let q = FileQuery {
                    words: args["words"].as_str().unwrap_or_default().chars().take(200).collect(),
                    kind: args["kind"].as_str().and_then(kind),
                    newest: args["newest"].as_bool().unwrap_or(false),
                };
                ensure!(!q.words.trim().is_empty() || q.kind.is_some() || q.newest, "say what to look for");
                let hits = i.find_files(q).await?;
                *self.files.lock() = hits.clone();
                let list: Vec<Value> =
                    hits.iter().enumerate().map(|(n, f)| json!({"number": n + 1, "name": f.name, "can_open": f.can_open})).collect();
                Ok(json!({"found": list, "note": "The user already sees this list with buttons."}))
            }
            "use_computer" => {
                let job = Job {
                    task: text(&args, "task")?.to_string(),
                    guide: args["guide"].as_bool().unwrap_or(false),
                    rules: i.settings.read().guardrails.clone(),
                    route: None,
                    hint: Vec::new(),
                };
                *self.screen.lock() = Some(job);
                self.screen_wanted.notify_one();
                Ok(json!({"started": true}))
            }
            "open_file" => {
                let n = args["number"].as_u64().and_then(|n| usize::try_from(n).ok()).and_then(|n| n.checked_sub(1));
                let hit = n.and_then(|n| i.results.lock().get(n).cloned()).ok_or_else(|| anyhow!("no file with that number"))?;
                ensure!(hit.can_open, "this is a program or script; only the user may open it");
                let name = hit.name.clone();
                i.open_hit(hit).await?;
                Ok(json!({"opened": name}))
            }
            "play_music" => {
                let q = text(&args, "query")?;
                let url = i.web.song_url(q).await.unwrap_or_else(|| youtube_search_url(q));
                let app = i.play(url).await?;
                Ok(json!({"playing": q, "opened_in": if app { "the installed YouTube Music app" } else { "the browser" }}))
            }
            "media_control" => {
                let key = match args["action"].as_str() {
                    Some("play_pause") => MediaKey::PlayPause,
                    Some("next") => MediaKey::Next,
                    Some("previous") => MediaKey::Previous,
                    _ => bail!("unknown action"),
                };
                i.blocking(move |_| system::media(key)).await?;
                Ok(json!({"sent": true}))
            }
            "set_volume" => {
                let v =
                    args["percent"].as_f64().filter(|v| (0.0..=100.0).contains(v)).ok_or_else(|| anyhow!("percent must be 0 to 100"))?;
                let v = i.blocking(move |_| system::set_volume(v.round() as u8)).await?;
                Ok(json!({"volume": v}))
            }
            "system_status" => Ok(json!({"status": i.status_text()})),
            "weather" => {
                Ok(json!({"weather": i.weather_text(args["place"].as_str().map(str::to_string).filter(|p| !p.trim().is_empty())).await?}))
            }
            "web_search" => {
                ensure!(i.settings.read().web_search, "web search is turned off in Settings");
                let q = text(&args, "query")?;
                ensure!(
                    self.searches.fetch_add(1, Ordering::SeqCst) < MOST_SEARCHES,
                    "enough searches for this reply; answer from what you have and say what you could not find"
                );
                i.set_state(State::Searching);
                self.looking.notify_one();
                let looked = i.brain.look_up(&i.endpoints(), q).await;
                let hits = if looked.is_none() { i.web.search(q).await } else { Vec::new() };
                i.set_state(State::Thinking);
                if let Some(looked) = looked {
                    self.web.store(true, Ordering::SeqCst);
                    let pages: Vec<Value> = looked.pages.iter().map(|(title, url)| json!({"title": title, "url": url})).collect();
                    return Ok(json!({"answer": looked.answer, "sources": pages}));
                }
                ensure!(
                    !hits.is_empty(),
                    "nothing was found on the internet; do not search again, answer from what you know and say that it is not freshly checked"
                );
                self.web.store(true, Ordering::SeqCst);
                let list: Vec<Value> = hits.iter().map(|h| json!({"title": h.title, "url": h.url, "snippet": h.snippet})).collect();
                Ok(json!({"results": list}))
            }
            "search_notes" => {
                let q = text(&args, "query")?.to_string();
                let found = i.blocking(move |i| Ok(i.knowledge.lock().search(&q, 4))).await?;
                Ok(json!({"notes": found.iter().map(|f| f.text.as_str()).collect::<Vec<_>>()}))
            }
            "remember" => {
                ensure!(!self.used_web(), "not allowed after reading web content; ask the user to say it directly");
                let fact = text(&args, "fact")?.to_string();
                let n = i.blocking(move |i| i.knowledge.lock().remember(&fact)).await?;
                i.emit_knowledge();
                i.drop_habit();
                Ok(json!({"saved": true, "total": n}))
            }
            "forget" => {
                let about = text(&args, "about")?.to_string();
                let gone = i.blocking(move |i| i.knowledge.lock().forget(&about)).await?;
                i.emit_knowledge();
                i.drop_habit();
                Ok(json!({"forgotten": gone}))
            }
            _ => bail!("no such tool"),
        }
    }
}

fn spec(name: &'static str, description: &'static str, properties: Value, required: &[&str]) -> ToolSpec {
    ToolSpec { name, description, parameters: json!({"type": "object", "properties": properties, "required": required}) }
}

impl ToolHost for Tools {
    fn specs(&self) -> Vec<ToolSpec> {
        let s = |d: &str| json!({"type": "string", "description": d});
        vec![
            spec(
                "open_app",
                "Open an installed app, website shortcut or standard folder on the user's PC.",
                json!({"name": s("Name, e.g. Chrome")}),
                &["name"],
            ),
            spec(
                "close_app",
                "Close an app, program or folder window that is open on the user's PC. The result says what happened, or that the user was asked first.",
                json!({"name": s("Name of the app or window, e.g. Chrome")}),
                &["name"],
            ),
            spec(
                "find_files",
                "Find files or folders on the user's PC by name. Results are shown to the user and numbered for open_file.",
                json!({
                    "words": s("Words from the file name, without the file type"),
                    "kind": {"type": "string", "enum": ["pdf", "image", "video", "audio", "document", "spreadsheet", "presentation", "archive", "code", "folder"]},
                    "newest": {"type": "boolean", "description": "Most recent first"}
                }),
                &[],
            ),
            spec(
                "use_computer",
                "See the user's screen and work in any app with mouse and keyboard: click, type, fill, edit, copy between apps, change app settings. \
                 Also for questions about what is on the screen. Use it when no other tool does the job. Call it alone and at once, without asking first.",
                json!({
                    "task": s("The whole task in clear words, with every detail the user gave and anything they taught you that applies"),
                    "guide": {"type": "boolean", "description": "true when the user wants to be shown how or where, and will do it themselves"}
                }),
                &["task"],
            ),
            spec("open_file", "Open a file from the latest find_files result.", json!({"number": {"type": "integer"}}), &["number"]),
            spec(
                "play_music",
                "Play a song, artist or mood on YouTube Music. It opens in the installed YouTube Music app when the PC has one.",
                json!({"query": s("What to play")}),
                &["query"],
            ),
            spec(
                "media_control",
                "Control whatever is playing.",
                json!({"action": {"type": "string", "enum": ["play_pause", "next", "previous"]}}),
                &["action"],
            ),
            spec("set_volume", "Set the PC volume.", json!({"percent": {"type": "integer"}}), &["percent"]),
            spec("system_status", "Battery, CPU, memory and disk of the PC.", json!({}), &[]),
            spec("weather", "Current weather and forecast. Without a place, the user's own city.", json!({"place": s("City")}), &[]),
            spec(
                "web_search",
                "Search the internet for current or unknown facts. Never put private details of the user in the query.",
                json!({"query": s("Search words")}),
                &["query"],
            ),
            spec("search_notes", "Search the user's own notes and remembered facts.", json!({"query": s("What to look for")}), &["query"]),
            spec(
                "remember",
                "Save something the user taught you so you know it in every later conversation: a correction, how they want something done, \
                 a preference, or a fact about them. Use it when they ask you to remember, and on your own when they teach or correct you.",
                json!({"fact": s("One clear sentence that will make sense later on its own")}),
                &["fact"],
            ),
            spec(
                "forget",
                "Delete saved memories that the user says are wrong or asks you to forget.",
                json!({"about": s("A few words that appear in the memory to delete")}),
                &["about"],
            ),
        ]
    }

    fn call<'a>(&'a self, name: &'a str, args: Value) -> Pin<Box<dyn Future<Output = Value> + Send + 'a>> {
        Box::pin(async move {
            tracing::info!(tool = name, "tool call");
            let outcome = self.run(name, args.clone()).await;
            self.calls.lock().push((name.to_string(), args, outcome.is_ok()));
            match outcome {
                Ok(value) => {
                    if !READ_ONLY.contains(&name) {
                        self.acted.store(true, Ordering::SeqCst);
                    }
                    value
                }
                Err(e) => json!({"error": format!("{e:#}")}),
            }
        })
    }
}
