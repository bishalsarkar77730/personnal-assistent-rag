#![allow(clippy::unwrap_used)]
#![cfg(windows)]

mod model_server;

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use model_server::{End, Mock, Reply};
use nova_core::desk::{Action, Button, Desk, Target, View};
use nova_core::events::ControlView;
use nova_core::llm::{Brain, Endpoints, Timeouts};
use nova_core::pilot::{Crew, Finish, Job, run};
use nova_core::screen::Desktop;
use serde_json::{Value, json};

#[derive(Default)]
struct Audience(Mutex<Vec<ControlView>>);

impl Crew for Audience {
    fn show(&self, view: ControlView) {
        self.0.lock().unwrap().push(view);
    }
    fn ask<'a>(&'a self, question: String) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        println!("asked: {question}");
        Box::pin(async { true })
    }
    fn instruction(&self) -> Option<String> {
        None
    }
    fn cancelled(&self) -> bool {
        false
    }
}

struct App(Child);

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn calls(calls: &[(&str, Value)]) -> Reply {
    let parts: Vec<Value> = calls.iter().map(|(name, args)| json!({"functionCall": {"name": name, "args": args}})).collect();
    Reply::sse(&[json!({"candidates": [{"content": {"role": "model", "parts": parts}, "finishReason": "STOP"}]})], End::Clean)
}

fn id(view: &View, role: &str, name: &str) -> u32 {
    view.elements.iter().find(|e| e.role == role && e.name == name).unwrap_or_else(|| panic!("{role} {name}: {:#?}", view.elements)).id
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "opens a window and moves the real mouse for a few seconds"]
async fn fills_a_real_form() {
    let folder = tempfile::tempdir().unwrap();
    let result = folder.path().join("items.txt");
    let script = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/form.ps1");
    let _form = App(Command::new("powershell")
        .args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-STA", "-File", script])
        .arg(&result)
        .spawn()
        .unwrap());
    let desk = Arc::new(Desktop::start().unwrap());
    let started = Instant::now();
    let view = loop {
        let looked = Instant::now();
        let view = desk.look(false).unwrap();
        if view.title == "Nova practice form" && view.elements.len() >= 3 {
            println!("look: {:?}, {} elements, app {}", looked.elapsed(), view.elements.len(), view.app);
            break view;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "form not in front, saw \"{}\"", view.title);
        std::thread::sleep(Duration::from_millis(200));
    };
    let looked = Instant::now();
    let picture = desk.look(true).unwrap().picture.unwrap();
    println!("look with picture: {:?}, {} KB, {:?}", looked.elapsed(), picture.jpeg.len() / 1024, picture.area);

    let (field, button) = (id(&view, "text field", "Shopping item"), id(&view, "button", "Add item"));
    let add = |text: &str| {
        calls(&[
            ("type_text", json!({"step": "Likhta hoon", "risky": false, "id": field, "text": text})),
            ("click", json!({"step": "Add karta hoon", "risky": false, "label": "Add item", "id": button})),
        ])
    };
    let model = Mock::start(vec![
        add("doodh"),
        add("अंडे"),
        calls(&[("finish", json!({"success": true, "summary": "Sir, doodh aur ande list mein hain."}))]),
        calls(&[("verdict", json!({"achieved": true, "summary": "Sir, doodh aur ande list mein hain."}))]),
    ])
    .await;
    let ep = Endpoints {
        ollama_url: "http://127.0.0.1:1".into(),
        ollama_model: "none".into(),
        gemini_url: model.url.clone(),
        gemini_model: "gemini-3.5-flash".into(),
        gemini_key: Some("key".into()),
        prefer_local: false,
    };
    let audience = Audience::default();
    let began = Instant::now();
    let finish = run(
        &Brain::new(Timeouts::default()),
        &ep,
        Job { task: "Form mein doodh aur ande add karo".into(), ..Job::default() },
        desk,
        &audience,
    )
    .await;
    println!("{finish:?} in {:?}, {} model calls", began.elapsed(), model.count());
    for v in audience.0.lock().unwrap().iter() {
        println!("  {:?}: {}", v.status, v.step);
    }
    assert_eq!(std::fs::read_to_string(&result).unwrap_or_default(), "doodh\nअंडे\n");
    assert!(matches!(finish, Finish::Done(_)));
}

fn look_until(desk: &Desktop, what: &str, ready: impl Fn(&View) -> bool) -> View {
    let started = Instant::now();
    loop {
        let view = desk.look(false).unwrap();
        if ready(&view) {
            return view;
        }
        assert!(started.elapsed() < Duration::from_secs(20), "{what}: \"{}\" {:#?}", view.title, view.elements);
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
#[ignore = "opens a browser window and moves the real mouse for a few seconds"]
fn picks_from_a_web_dropdown() {
    let profile = tempfile::tempdir().unwrap();
    let page = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/dropdown.html").replace('\\', "/");
    let _browser = App(Command::new("C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe")
        .arg(format!("--user-data-dir={}", profile.path().display()))
        .args(["--no-first-run", "--inprivate", "--disable-extensions", "--no-default-browser-check", "--window-size=700,500"])
        .arg(format!("--app=file:///{page}"))
        .spawn()
        .unwrap());
    let desk = Desktop::start().unwrap();
    let click = |id| desk.act(&Action::Click { target: Target::Element(id), button: Button::Left, count: 1 }).unwrap();
    let view = look_until(&desk, "page", |v| v.title.contains("Nova practice page") && v.elements.iter().any(|e| e.role == "dropdown"));
    click(view.elements.iter().find(|e| e.role == "dropdown").unwrap().id);
    desk.settle(Duration::from_secs(2));
    let view = look_until(&desk, "options", |v| v.elements.iter().any(|e| e.name == "Kolkata"));
    let option = view.elements.iter().find(|e| e.name == "Kolkata").unwrap();
    if let Ok(folder) = std::env::var("NOVA_TEST_SHOTS") {
        std::fs::write(PathBuf::from(folder).join("dropdown.jpg"), desk.look(true).unwrap().picture.unwrap().jpeg).unwrap();
        println!("{option:?} windows {:?}", view.windows);
    }
    click(option.id);
    desk.settle(Duration::from_secs(2));
    look_until(&desk, "choice", |v| v.title.contains("Nova practice page Kolkata"));
}
