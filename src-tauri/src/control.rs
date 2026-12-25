use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use nova_core::assistant::Assistant;
use nova_core::events::{ControlView, Mark};
use parking_lot::Mutex;
use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, Monitor, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder};

use crate::shell::show_quietly;

const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 92.0;
const TALLEST: f64 = 200.0;
const LINGER: Duration = Duration::from_secs(4);

static CHANGE: AtomicU64 = AtomicU64::new(0);
static MARKS: Mutex<Option<Marks>> = Mutex::new(None);

#[derive(Clone, Serialize)]
struct Origin {
    x: i32,
    y: i32,
}

#[derive(Clone, Serialize)]
pub struct Marks {
    marks: Vec<Mark>,
    origin: Origin,
    scale: f64,
}

pub fn update(app: &AppHandle, view: Option<ControlView>) {
    let change = CHANGE.fetch_add(1, Ordering::SeqCst) + 1;
    let handle = app.clone();
    let result = match view {
        Some(view) => app.run_on_main_thread(move || {
            if let Err(e) = show(&handle, &view) {
                tracing::error!(error = %e, "control panel failed");
            }
        }),
        None => {
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(LINGER).await;
                if CHANGE.load(Ordering::SeqCst) == change {
                    let app = handle.clone();
                    let _ = handle.run_on_main_thread(move || close(&app));
                }
            });
            app.run_on_main_thread({
                let app = app.clone();
                move || close_marks(&app)
            })
        }
    };
    if let Err(e) = result {
        tracing::error!(error = %e, "main thread unavailable");
    }
}

fn show(app: &AppHandle, view: &ControlView) -> tauri::Result<()> {
    if app.get_webview_window("control").is_none() {
        if let Some(main) = app.get_webview_window("main") {
            main.minimize()?;
        }
        let panel = WebviewWindowBuilder::new(app, "control", WebviewUrl::App("control.html".into()))
            .data_directory(crate::shell::web_folder(app))
            .title("Nova")
            .inner_size(WIDTH, HEIGHT)
            .resizable(false)
            .maximizable(false)
            .minimizable(false)
            .decorations(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .content_protected(true)
            .focused(false)
            .visible(false)
            .build()?;
        if let Some(m) = panel.primary_monitor()? {
            let width = (WIDTH * m.scale_factor()) as i32;
            panel.set_position(PhysicalPosition::new(m.position().x + (m.size().width as i32 - width) / 2, m.position().y))?;
        }
        show_quietly(&panel, true)?;
    }
    app.emit_to("control", "control", view)?;
    if view.marks.is_empty() {
        close_marks(app);
        return Ok(());
    }
    show_marks(app, view)
}

fn holds(monitor: &Monitor, mark: &Mark) -> bool {
    let (at, size) = (monitor.position(), monitor.size());
    let (x, y) = (mark.area.x + mark.area.width / 2, mark.area.y + mark.area.height / 2);
    (at.x..at.x + size.width as i32).contains(&x) && (at.y..at.y + size.height as i32).contains(&y)
}

fn show_marks(app: &AppHandle, view: &ControlView) -> tauri::Result<()> {
    let monitors = app.available_monitors()?;
    let Some(monitor) = monitors.iter().find(|m| holds(m, &view.marks[0])).or(monitors.first()) else { return Ok(()) };
    let marks = Marks {
        marks: view.marks.clone(),
        origin: Origin { x: monitor.position().x, y: monitor.position().y },
        scale: monitor.scale_factor(),
    };
    *MARKS.lock() = Some(marks.clone());
    let window = match app.get_webview_window("marks") {
        Some(window) => window,
        None => WebviewWindowBuilder::new(app, "marks", WebviewUrl::App("marks.html".into()))
            .data_directory(crate::shell::web_folder(app))
            .title("Nova")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .content_protected(true)
            .focused(false)
            .focusable(false)
            .visible(false)
            .build()?,
    };
    window.set_ignore_cursor_events(true)?;
    window.set_position(*monitor.position())?;
    window.set_size(*monitor.size())?;
    show_quietly(&window, true)?;
    app.emit_to("marks", "marks", marks)
}

fn close_marks(app: &AppHandle) {
    *MARKS.lock() = None;
    if let Some(w) = app.get_webview_window("marks") {
        let _ = w.destroy();
    }
}

fn close(app: &AppHandle) {
    close_marks(app);
    if let Some(w) = app.get_webview_window("control") {
        let _ = w.destroy();
    }
}

#[tauri::command]
pub fn control_state(assistant: State<'_, Assistant>) -> Option<ControlView> {
    assistant.control()
}

#[tauri::command]
pub fn marks_state() -> Option<Marks> {
    MARKS.lock().clone()
}

#[tauri::command]
pub fn control_stop(app: AppHandle, assistant: State<'_, Assistant>) {
    if assistant.control().is_some() {
        assistant.stop();
    } else {
        close(&app);
    }
}

#[tauri::command]
pub fn control_size(app: AppHandle, height: f64) -> Result<(), String> {
    let panel = app.get_webview_window("control").ok_or("The panel is closed.")?;
    panel.set_size(LogicalSize::new(WIDTH, height.clamp(HEIGHT, TALLEST))).map_err(|e| e.to_string())
}
