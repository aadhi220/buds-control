//! Small app settings stored as `key=value` lines in %APPDATA%\BudsControl\settings.txt.

use std::collections::BTreeMap;
use std::fs;

fn load() -> BTreeMap<String, String> {
    let path = crate::history::dir().join("settings.txt");
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_string(), v.trim().to_string())))
        .collect()
}

pub fn get_bool(key: &str, default: bool) -> bool {
    load().get(key).map_or(default, |v| v == "1" || v == "true")
}

pub fn get_str(key: &str) -> Option<String> {
    load().remove(key)
}

pub fn set_bool(key: &str, value: bool) {
    set_str(key, if value { "1" } else { "0" });
}

pub fn set_str(key: &str, value: &str) {
    let mut all = load();
    all.insert(key.to_string(), value.to_string());
    let _ = fs::create_dir_all(crate::history::dir());
    let text: String = all.iter().map(|(k, v)| format!("{k}={v}\n")).collect();
    let _ = fs::write(crate::history::dir().join("settings.txt"), text);
}
