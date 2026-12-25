use std::fs;

#[test]
fn every_window_permission_file_is_switched_on() {
    let config: serde_json::Value = serde_json::from_str(&fs::read_to_string("tauri.conf.json").unwrap()).unwrap();
    let mut listed: Vec<String> = serde_json::from_value(config["app"]["security"]["capabilities"].clone()).unwrap();
    let mut files: Vec<String> =
        fs::read_dir("capabilities").unwrap().map(|f| f.unwrap().path().file_stem().unwrap().to_string_lossy().into_owned()).collect();
    listed.sort();
    files.sort();
    assert_eq!(listed, files);
}
