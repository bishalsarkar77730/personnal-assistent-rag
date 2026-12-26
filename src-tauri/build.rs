const COMMANDS: &[&str] = &[
    "snapshot",
    "open_link",
    "pick_folder",
    "phone_add",
    "phone_add_cancel",
    "phone_answer",
    "phone_remove",
    "send",
    "stop",
    "answer",
    "clear_chat",
    "save_settings",
    "set_api_key",
    "clear_api_key",
    "install_bundle",
    "remove_bundle",
    "add_knowledge",
    "train",
    "stop_training",
    "storage",
    "move_data",
    "open_file",
    "reveal_file",
    "browser_nav",
    "browser_go",
    "media",
    "watched_state",
    "watched_stop",
    "control_state",
    "control_stop",
    "control_size",
    "marks_state",
    "orb_state",
];

fn main() {
    let attributes = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(COMMANDS));
    if let Err(e) = tauri_build::try_build(attributes) {
        println!("cargo::error={e:#}");
        std::process::exit(1);
    }
}
