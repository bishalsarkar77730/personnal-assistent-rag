use std::path::PathBuf;

use nova_core::assistant::Assistant;
use nova_core::assistant::learned::LearnedView;
use nova_core::config::Settings;
use nova_core::events::Snapshot;
use nova_core::link::firewall;
use nova_core::storage::{Choice, StorageView};
use serde::Serialize;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

type Reply<T = ()> = Result<T, String>;

fn plain(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Serialize)]
pub struct Opening {
    #[serde(flatten)]
    engine: Snapshot,
    hotkey: Option<&'static str>,
}

#[tauri::command(async)]
pub fn snapshot(assistant: State<'_, Assistant>) -> Opening {
    Opening { engine: assistant.snapshot(), hotkey: crate::shell::hotkey() }
}

#[tauri::command]
pub async fn pick_folder(app: AppHandle) -> Reply<Option<String>> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    app.dialog().file().pick_folder(move |p| {
        let _ = tx.send(p);
    });
    let picked = rx.await.map_err(|e| e.to_string())?;
    picked.map(|p| p.into_path().map(|p| p.display().to_string()).map_err(|e| e.to_string())).transpose()
}

#[tauri::command]
pub async fn open_link(assistant: State<'_, Assistant>, url: String) -> Reply {
    let link = url::Url::parse(&url).map_err(|e| e.to_string())?;
    if !matches!(link.scheme(), "http" | "https") {
        return Err("Only web links can be opened.".into());
    }
    assistant.visit(link.into()).await.map_err(plain)
}

#[tauri::command]
pub async fn send(assistant: State<'_, Assistant>, text: String) -> Reply {
    assistant.send(&text).await;
    Ok(())
}

#[tauri::command]
pub fn stop(assistant: State<'_, Assistant>) {
    assistant.stop();
}

#[tauri::command]
pub async fn answer(assistant: State<'_, Assistant>, yes: bool) -> Reply {
    assistant.answer(yes).await;
    Ok(())
}

#[tauri::command]
pub fn clear_chat(assistant: State<'_, Assistant>) {
    assistant.clear_chat();
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, assistant: State<'_, Assistant>, settings: Settings) -> Reply {
    let now = assistant.settings();
    let opening = (settings.phone_access && !now.phone_access) || (settings.screen_view && !now.screen_view);
    if settings.phone_access && opening {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let ready = firewall::is_open_from_anywhere(&exe) || firewall::request(&exe, firewall::OPEN).await.map_err(plain)?;
        if !ready && !firewall::is_open(&exe) {
            return Err("Phone access stays off, because Windows was not given permission to let your phone reach Nova.".into());
        }
    }
    let before = assistant.settings();
    let system_changed = (before.hotkey_enabled, before.start_with_windows) != (settings.hotkey_enabled, settings.start_with_windows);
    assistant.save_settings(settings).map_err(plain)?;
    if !system_changed {
        return Ok(());
    }
    match crate::shell::apply_system_settings(&app).as_slice() {
        [] => Ok(()),
        problems => Err(problems.join("\n")),
    }
}

#[tauri::command]
pub async fn set_api_key(assistant: State<'_, Assistant>, key: String) -> Reply {
    assistant.set_api_key(&key).await.map_err(plain)
}

#[tauri::command(async)]
pub fn clear_api_key(assistant: State<'_, Assistant>) -> Reply {
    assistant.clear_api_key().map_err(plain)
}

#[tauri::command]
pub async fn install_bundle(assistant: State<'_, Assistant>, name: String) -> Reply {
    assistant.install_bundle(&name).map_err(plain)
}

#[tauri::command]
pub async fn remove_bundle(assistant: State<'_, Assistant>, name: String) -> Reply {
    assistant.remove_bundle(&name).await.map_err(plain)
}

#[tauri::command]
pub async fn add_knowledge(app: AppHandle, assistant: State<'_, Assistant>, folder: bool) -> Reply<usize> {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let dialog = app.dialog().file();
    if folder {
        dialog.pick_folder(move |p| {
            let _ = tx.send(p.map(|p| vec![p]).unwrap_or_default());
        });
    } else {
        dialog.add_filter("Text", &["txt", "md"]).pick_files(move |p| {
            let _ = tx.send(p.unwrap_or_default());
        });
    }
    let mut added = 0;
    for path in rx.await.map_err(|e| e.to_string())? {
        added += assistant.add_knowledge(path.into_path().map_err(|e| e.to_string())?).await.map_err(plain)?;
    }
    Ok(added)
}

#[tauri::command]
pub async fn train(assistant: State<'_, Assistant>) -> Reply {
    assistant.train().map_err(plain)
}

#[tauri::command]
pub fn stop_training(assistant: State<'_, Assistant>) {
    assistant.stop_training();
}

#[tauri::command(async)]
pub fn storage(assistant: State<'_, Assistant>) -> StorageView {
    assistant.storage()
}

#[tauri::command(async)]
pub fn move_data(app: AppHandle, assistant: State<'_, Assistant>, folder: Option<PathBuf>, adopt: bool) -> Reply<bool> {
    match assistant.move_data(folder.as_deref(), adopt).map_err(plain)? {
        Choice::Occupied => Ok(false),
        Choice::Ready => {
            app.request_restart();
            Ok(true)
        }
    }
}

#[tauri::command(async)]
pub fn learned(assistant: State<'_, Assistant>) -> LearnedView {
    assistant.learned()
}

#[tauri::command(async)]
pub fn forget_learned(assistant: State<'_, Assistant>, kind: String, key: String) -> Reply {
    match kind.as_str() {
        "memory" => assistant.forget_memory(&key),
        "shortcut" => assistant.forget_shortcut(&key),
        "screen_task" => assistant.forget_screen_task(&key),
        _ => Err(anyhow::anyhow!("there is nothing of that kind to forget")),
    }
    .map_err(plain)
}

#[tauri::command(async)]
pub fn save_routine(assistant: State<'_, Assistant>, name: String, steps: Vec<String>) -> Reply {
    assistant.save_routine(&name, steps).map(drop).map_err(plain)
}

#[tauri::command(async)]
pub fn delete_routine(assistant: State<'_, Assistant>, name: String) -> Reply {
    assistant.delete_routine(&name).map_err(plain)
}

#[tauri::command(async)]
pub fn open_file(assistant: State<'_, Assistant>, path: String) -> Reply {
    assistant.open_file(&path).map_err(plain)
}

#[tauri::command(async)]
pub fn reveal_file(assistant: State<'_, Assistant>, path: String) -> Reply {
    assistant.reveal_file(&path).map_err(plain)
}

#[tauri::command(async)]
pub fn phone_add(assistant: State<'_, Assistant>) {
    assistant.phone_add();
}

#[tauri::command(async)]
pub fn phone_add_cancel(assistant: State<'_, Assistant>) {
    assistant.phone_add_cancel();
}

#[tauri::command(async)]
pub fn phone_answer(assistant: State<'_, Assistant>, yes: bool) {
    assistant.phone_answer(yes);
}

#[tauri::command(async)]
pub fn phone_remove(assistant: State<'_, Assistant>, id: String) -> Reply {
    assistant.phone_remove(&id).map_err(plain)
}

#[tauri::command(async)]
pub fn voice_teach(assistant: State<'_, Assistant>) -> Reply {
    assistant.voice_teach().map_err(plain)
}

#[tauri::command(async)]
pub fn voice_teach_cancel(assistant: State<'_, Assistant>) {
    assistant.voice_teach_cancel();
}

#[tauri::command(async)]
pub fn voice_forget(assistant: State<'_, Assistant>) -> Reply {
    assistant.voice_forget().map_err(plain)
}
