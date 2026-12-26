use nova_core::assistant::Assistant;
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, State, WebviewUrl, WebviewWindowBuilder};

use crate::shell::show_quietly;

const WIDTH: f64 = 380.0;
const HEIGHT: f64 = 44.0;

pub fn update(app: &AppHandle, phone: Option<String>) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || match phone {
        Some(phone) => {
            if let Err(e) = show(&handle, &phone) {
                tracing::error!(error = %e, "the viewing bar failed");
                handle.state::<Assistant>().stop_viewing();
            }
        }
        None => {
            if let Some(bar) = handle.get_webview_window("watched") {
                let _ = bar.destroy();
            }
        }
    });
    if let Err(e) = result {
        tracing::error!(error = %e, "main thread unavailable");
    }
}

fn show(app: &AppHandle, phone: &str) -> tauri::Result<()> {
    if app.get_webview_window("watched").is_none() {
        let bar = WebviewWindowBuilder::new(app, "watched", WebviewUrl::App("watched.html".into()))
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
        if let Some(m) = bar.primary_monitor()? {
            let width = (WIDTH * m.scale_factor()) as i32;
            bar.set_position(PhysicalPosition::new(m.position().x + (m.size().width as i32 - width) / 2, m.position().y))?;
        }
        show_quietly(&bar, true)?;
    }
    app.emit_to("watched", "watched", phone)
}

#[tauri::command]
pub fn watched_state(assistant: State<'_, Assistant>) -> Option<String> {
    assistant.watched_by()
}

#[tauri::command]
pub fn watched_stop(assistant: State<'_, Assistant>) {
    assistant.stop_viewing();
}
