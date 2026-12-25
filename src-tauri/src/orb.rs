use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use nova_core::assistant::Assistant;
use nova_core::events::{Moment, State as Mood};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder};

use crate::shell::show_quietly;

const SIDE: f64 = 380.0;
const GAP: f64 = 12.0;
const FADE: Duration = Duration::from_millis(700);
const KEEP: Duration = Duration::from_secs(45);

static CHANGE: AtomicU64 = AtomicU64::new(0);
static SHOWN: AtomicBool = AtomicBool::new(false);

pub fn refresh(app: &AppHandle) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        let moment = handle.state::<Assistant>().moment();
        let result = if wanted(&handle, moment.state) { show(&handle, &moment) } else { hide(&handle) };
        if let Err(e) = result {
            tracing::warn!(error = %e, "floating animation failed");
        }
    });
    if let Err(e) = result {
        tracing::error!(error = %e, "main thread unavailable");
    }
}

pub fn level(app: &AppHandle, level: u8) {
    if SHOWN.load(Ordering::SeqCst) {
        let _ = app.emit_to("orb", "level", level);
    }
}

fn wanted(app: &AppHandle, mood: Mood) -> bool {
    let assistant = app.state::<Assistant>();
    let in_use = app.get_webview_window("main").is_some_and(|w| w.is_focused().unwrap_or(false));
    if in_use || assistant.gaming() || app.get_webview_window("control").is_some() || !assistant.settings().floating_core {
        return false;
    }
    match mood {
        Mood::Listening | Mood::Speaking => true,
        Mood::Thinking | Mood::Searching => SHOWN.load(Ordering::SeqCst),
        Mood::Idle => false,
    }
}

fn show(app: &AppHandle, moment: &Moment) -> tauri::Result<()> {
    CHANGE.fetch_add(1, Ordering::SeqCst);
    let window = match app.get_webview_window("orb") {
        Some(window) => window,
        None => WebviewWindowBuilder::new(app, "orb", WebviewUrl::App("orb.html".into()))
            .data_directory(crate::shell::web_folder(app))
            .title("Nova")
            .inner_size(SIDE, SIDE)
            .resizable(false)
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
    if !SHOWN.swap(true, Ordering::SeqCst) {
        window.set_ignore_cursor_events(true)?;
        let under_pointer = app.cursor_position().ok().and_then(|p| app.monitor_from_point(p.x, p.y).ok().flatten());
        if let Some(m) = under_pointer.or(app.primary_monitor()?) {
            let (area, scale) = (m.work_area(), m.scale_factor());
            let side = (SIDE * scale) as i32;
            let x = area.position.x + (area.size.width as i32 - side) / 2;
            let y = area.position.y + area.size.height as i32 - side - (GAP * scale) as i32;
            window.set_position(PhysicalPosition::new(x, y))?;
        }
        show_quietly(&window, true)?;
    }
    app.emit_to("orb", "orb", moment)
}

fn hide(app: &AppHandle) -> tauri::Result<()> {
    if !SHOWN.swap(false, Ordering::SeqCst) {
        return Ok(());
    }
    let change = CHANGE.fetch_add(1, Ordering::SeqCst) + 1;
    app.emit_to("orb", "orb", Moment { state: Mood::Idle, text: String::new() })?;
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for (wait, last) in [(FADE, false), (KEEP, true)] {
            tokio::time::sleep(wait).await;
            let handle = app.clone();
            let _ = app.run_on_main_thread(move || {
                if CHANGE.load(Ordering::SeqCst) != change {
                    return;
                }
                if let Some(w) = handle.get_webview_window("orb") {
                    let _ = if last { w.destroy() } else { show_quietly(&w, false) };
                }
            });
        }
    });
    Ok(())
}

#[tauri::command]
pub fn orb_state(assistant: State<'_, Assistant>) -> Moment {
    assistant.moment()
}
