use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nova_core::assistant::Assistant;
use nova_core::events::Event;
use parking_lot::Mutex;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogKind};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::mpsc::UnboundedReceiver;

const HOTKEYS: [&str; 4] = ["Ctrl+Alt+N", "Ctrl+Alt+J", "Ctrl+Alt+Space", "Ctrl+Shift+F9"];
static ACTIVE_HOTKEY: Mutex<Option<&str>> = Mutex::new(None);

pub fn hotkey() -> Option<&'static str> {
    *ACTIVE_HOTKEY.lock()
}

const RECOVERY_PAUSE: Duration = Duration::from_millis(400);

pub fn show_main(app: &AppHandle) {
    let handle = app.clone();
    let result = app.run_on_main_thread(move || {
        if let Some(w) = handle.get_webview_window("main") {
            if w.url().is_err() {
                tracing::warn!("window stopped responding, opening a new one");
                let _ = w.destroy();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(RECOVERY_PAUSE).await;
                    show_main(&handle);
                });
                return;
            }
            let _ = w.unminimize();
            let _ = w.show();
            let _ = w.set_focus();
            return;
        }
        let built = WebviewWindowBuilder::new(&handle, "main", WebviewUrl::App("index.html".into()))
            .data_directory(web_folder(&handle))
            .title("Nova")
            .inner_size(1080.0, 840.0)
            .prevent_overflow()
            .min_inner_size(320.0, 360.0)
            .center()
            .on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost"))
            .build();
        match built {
            Ok(w) => {
                let _ = w.set_focus();
                handle.state::<Assistant>().set_visible(true);
            }
            Err(e) => {
                tracing::error!(error = %e, "cannot open window");
                handle
                    .dialog()
                    .message(format!("The Nova window could not be opened.\n\n{e}\n\nReinstalling Nova repairs the Microsoft WebView2 component it needs."))
                    .kind(MessageDialogKind::Error)
                    .show(|_| {});
            }
        }
    });
    if let Err(e) = result {
        tracing::error!(error = %e, "main thread unavailable");
    }
}

pub fn main_closed(app: &AppHandle) {
    static TOLD: AtomicBool = AtomicBool::new(false);
    app.state::<Assistant>().set_visible(false);
    crate::orb::refresh(app);
    if !TOLD.swap(true, Ordering::SeqCst) {
        notify(
            app,
            nova_core::persona::me("Nova abhi bhi chal raha hai", "Nova abhi bhi chal rahi hai"),
            "Phone aur awaaz se kaam chalta rahega. Poora band karne ke liye tray icon par right-click karein.",
        );
    }
}

pub fn track_visibility(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        app.state::<Assistant>().set_visible(!w.is_minimized().unwrap_or(false));
    }
    crate::orb::refresh(app);
}

pub fn notify(app: &AppHandle, title: &str, body: &str) {
    if let Err(e) = app.notification().builder().title(title).body(body).show() {
        tracing::warn!(error = %e, "notification failed");
    }
}

pub fn forward_events(app: AppHandle, mut events: UnboundedReceiver<Event>) {
    tauri::async_runtime::spawn(async move {
        let mut asking = false;
        while let Some(event) = events.recv().await {
            match event {
                Event::Control { control } => crate::control::update(&app, control),
                Event::Watched { phone } => crate::watched::update(&app, phone),
                Event::Browse { url } => crate::browser::open(&app, &url),
                Event::Phones { phones } => {
                    let asked = phones.request.is_some();
                    if asked && !asking {
                        show_main(&app);
                        notify(&app, "Naya phone judna chahta hai", "Nova mein number milaakar haan ya na kahein.");
                    }
                    asking = asked;
                    let _ = app.emit_to("main", "nova", &Event::Phones { phones });
                }
                event => {
                    match &event {
                        Event::State { .. } | Event::System { .. } | Event::Settings { .. } => crate::orb::refresh(&app),
                        Event::Level { level } => crate::orb::level(&app, *level),
                        _ => {}
                    }
                    if let Err(e) = app.emit_to("main", "nova", &event) {
                        tracing::warn!(error = %e, "event not delivered");
                    }
                }
            }
        }
    });
}

pub fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Nova", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("tray")
        .tooltip("Nova")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, e| match e.id().as_ref() {
            "open" => show_main(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn apply_system_settings(app: &AppHandle) -> Vec<String> {
    let settings = app.state::<Assistant>().settings();
    let mut problems = Vec::new();

    let auto = app.autolaunch();
    if auto.is_enabled().unwrap_or(false) != settings.start_with_windows {
        let result = if settings.start_with_windows { auto.enable() } else { auto.disable() };
        if let Err(e) = result {
            problems.push(format!("Start with Windows could not be changed: {e}"));
        }
    }

    let mut active = ACTIVE_HOTKEY.lock();
    if active.is_some() != settings.hotkey_enabled {
        let keys = app.global_shortcut();
        if let Some(key) = active.take() {
            if let Err(e) = keys.unregister(key) {
                problems.push(format!("{key} could not be switched off: {e}"));
            }
        } else {
            *active = HOTKEYS.into_iter().find(|key| {
                keys.on_shortcut(*key, |app, _, e| {
                    if e.state == ShortcutState::Pressed {
                        show_main(app);
                    }
                })
                .inspect_err(|e| tracing::info!(key, error = %e, "shortcut is taken"))
                .is_ok()
            });
            if active.is_none() {
                problems.push(format!("Other programs already use {}.", HOTKEYS.join(", ")));
            }
        }
    }
    drop(active);
    for p in &problems {
        tracing::warn!("{p}");
    }
    problems
}

pub fn web_folder(app: &AppHandle) -> PathBuf {
    app.state::<Assistant>().paths().root().to_path_buf()
}

pub fn show_quietly(window: &tauri::WebviewWindow, on: bool) -> tauri::Result<()> {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNOACTIVATE, ShowWindow};
    let handle = HWND(window.hwnd()?.0);
    unsafe {
        let _ = ShowWindow(handle, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
    }
    Ok(())
}

pub fn fatal(text: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};
    unsafe {
        MessageBoxW(None, &HSTRING::from(text), w!("Nova"), MB_OK | MB_ICONERROR);
    }
}
