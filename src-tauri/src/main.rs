#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod browser;
mod commands;
mod control;
mod orb;
mod shell;
mod watched;

use std::path::PathBuf;
use std::time::Duration;

use anyhow::Context;
use nova_core::assistant::Assistant;
use nova_core::config::Paths;
use nova_core::storage::Storage;
use nova_core::{link, storage, vault};
use tauri::{Manager, RunEvent, WindowEvent};
use tracing_subscriber::EnvFilter;

const IDENTIFIER: &str = "com.bishalsarkar.nova";
const DRIVE_PATIENCE: Duration = Duration::from_secs(20);

fn main() {
    if let Some(code) = link::firewall::run_from_args() {
        std::process::exit(code);
    }
    if std::env::args().any(|a| a == "--forget-everything") {
        let forgotten = [home().is_none_or(|home| storage::forget(&home)), vault::forget_windows_copies()];
        std::process::exit(i32::from(forgotten.contains(&false)));
    }
    if let Err(e) = run() {
        tracing::error!(error = %format!("{e:#}"), "cannot start");
        shell::fatal(&format!("Nova could not start.\n\n{e:#}"));
        std::process::exit(1);
    }
}

fn home() -> Option<PathBuf> {
    std::env::var_os("NOVA_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("LOCALAPPDATA").map(|local| PathBuf::from(local).join(IDENTIFIER)))
}

fn run() -> anyhow::Result<()> {
    let context = tauri::generate_context!();
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            if app.try_state::<Assistant>().is_some() {
                shell::show_main(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .plugin(tauri_plugin_autostart::Builder::new().args(["--hidden"]).build())
        .invoke_handler(tauri::generate_handler![
            commands::snapshot,
            commands::open_link,
            commands::pick_folder,
            commands::phone_add,
            commands::phone_add_cancel,
            commands::phone_answer,
            commands::phone_remove,
            commands::voice_teach,
            commands::voice_teach_cancel,
            commands::voice_forget,
            commands::send,
            commands::stop,
            commands::answer,
            commands::clear_chat,
            commands::save_settings,
            commands::set_api_key,
            commands::clear_api_key,
            commands::install_bundle,
            commands::remove_bundle,
            commands::add_knowledge,
            commands::train,
            commands::stop_training,
            commands::storage,
            commands::move_data,
            commands::open_file,
            commands::reveal_file,
            commands::learned,
            commands::forget_learned,
            commands::save_routine,
            commands::delete_routine,
            browser::browser_nav,
            browser::browser_go,
            browser::media,
            watched::watched_state,
            watched::watched_stop,
            control::control_state,
            control::control_stop,
            control::control_size,
            control::marks_state,
            orb::orb_state,
        ])
        .setup(|app| {
            let hidden = std::env::args().any(|a| a == "--hidden");
            let home = home().context("Windows did not say where app data belongs")?;
            if Storage::is_moving(&home) {
                shell::notify(app.handle(), "Nova", "Moving your data to the new folder. Nova opens when it is done.");
            }
            let storage = Storage::open(&home, if hidden { DRIVE_PATIENCE } else { Duration::ZERO })?;
            let news = storage.has_news();
            let paths = Paths::new(storage.root())?;
            app.manage(start_logging(&paths));
            log_panics();
            tracing::info!(version = env!("CARGO_PKG_VERSION"), "starting");

            let _runtime = tauri::async_runtime::handle().inner().enter();
            let (assistant, events) = Assistant::start(storage)?;
            app.manage(assistant);
            shell::forward_events(app.handle().clone(), events);
            shell::build_tray(app.handle())?;
            shell::apply_system_settings(app.handle());
            if hidden && !news {
                app.state::<Assistant>().set_visible(false);
            } else {
                shell::show_main(app.handle());
            }
            Ok(())
        });

    builder.build(context)?.run(|app, event| match event {
        RunEvent::ExitRequested { code: None, api, .. } => api.prevent_exit(),
        RunEvent::WindowEvent { label, event, .. } => match (label.as_str(), event) {
            ("main", WindowEvent::Destroyed) => shell::main_closed(app),
            ("main", WindowEvent::Resized(_) | WindowEvent::Focused(_)) => shell::track_visibility(app),
            ("browser", WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. }) => browser::layout(app),
            _ => {}
        },
        _ => {}
    });
    Ok(())
}

struct LogGuard(#[allow(dead_code)] tracing_appender::non_blocking::WorkerGuard);

fn start_logging(paths: &Paths) -> Option<LogGuard> {
    let file = tracing_appender::rolling::Builder::new()
        .rotation(tracing_appender::rolling::Rotation::DAILY)
        .filename_prefix("nova")
        .filename_suffix("log")
        .max_log_files(5)
        .build(paths.logs())
        .ok()?;
    let (writer, guard) = tracing_appender::non_blocking(file);
    let filter = EnvFilter::try_from_env("NOVA_LOG")
        .unwrap_or_else(|_| EnvFilter::new("warn,nova=info,nova_core=info,whisper_rs=error,ort=error,tauri_runtime_wry=off"));
    tracing_subscriber::fmt().with_env_filter(filter).with_ansi(false).with_writer(writer).try_init().ok()?;
    Some(LogGuard(guard))
}

fn log_panics() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        tracing::error!(panic = %info, "internal error");
        default(info);
    }));
}
