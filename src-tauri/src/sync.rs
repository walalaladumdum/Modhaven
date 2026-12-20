//! Optionen (options.txt) zwischen Instanzen abgleichen.

use crate::*;

/// Gruppen von Minecraft-Optionen, die zwischen Instanzen abgeglichen werden können.
pub(crate) const SYNC_CATEGORIES: &[&str] = &["controls", "graphics", "sound", "language", "servers"];

pub(crate) fn option_category(key: &str) -> Option<&'static str> {
    if key.starts_with("key_") || matches!(key, "mouseSensitivity" | "invertYMouse" | "autoJump" | "toggleCrouch" | "toggleSprint" | "rawMouseInput" | "discreteMouseScroll" | "mouseWheelSensitivity" | "touchscreen") { return Some("controls"); }
    if key.starts_with("soundCategory_") { return Some("sound"); }
    if key == "lang" { return Some("language"); }
    if matches!(key, "renderDistance" | "simulationDistance" | "graphicsMode" | "fancyGraphics" | "ao" | "biomeBlendRadius" | "maxFps" | "enableVsync" | "guiScale" | "particles" | "entityShadows" | "entityDistanceScaling" | "renderClouds" | "mipmapLevels" | "bobView" | "viewBobbing" | "fov" | "gamma" | "screenEffectScale" | "fovEffectScale") { return Some("graphics"); }
    None
}

/// Vor Minecraft 1.13 speichern Tasten und manche Werte anders – es wird nur innerhalb derselben "Ära" abgeglichen.
pub(crate) fn sync_era(version: &str) -> &'static str {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|v| v.parse::<u32>().ok());
    let minor = parts.next().and_then(|v| v.parse::<u32>().ok());
    if major == Some(1) && minor.is_some_and(|m| m < 13) { "legacy" } else { "modern" }
}

pub(crate) fn sync_categories(app: &tauri::AppHandle) -> Vec<String> {
    settings_read(app).get("optionsSync").and_then(|v| v.get("categories")).and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

#[tauri::command]
pub(crate) fn get_options_sync(app: tauri::AppHandle) -> Vec<String> { sync_categories(&app) }

#[tauri::command]
pub(crate) fn set_options_sync(app: tauri::AppHandle, categories: Vec<String>) -> Result<(), String> {
    if categories.iter().any(|c| !SYNC_CATEGORIES.contains(&c.as_str())) { return Err("Unbekannte Kategorie für den Abgleich.".into()); }
    settings_set(&app, "optionsSync", serde_json::json!({ "categories": categories }))
}

pub(crate) type SyncMaster = BTreeMap<String, BTreeMap<String, String>>;

pub(crate) fn read_sync_master(shared: &Path) -> SyncMaster {
    fs::read(shared.join("synced-options.json")).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

/// Vor dem Start: gemeinsame Optionen (und Serverliste) in die Instanz übernehmen.
pub(crate) fn sync_options_before_launch(app: &tauri::AppHandle, mc_dir: &Path, version: &str, enabled: bool) {
    if !enabled { return; }
    let categories = sync_categories(app);
    if categories.is_empty() { return; }
    let Ok(shared) = shared_minecraft_dir(app) else { return; };
    let master = read_sync_master(&shared);
    if let Some(values) = master.get(sync_era(version)) {
        let mut remaining: BTreeMap<String, String> = values.iter()
            .filter(|(key, _)| option_category(key).is_some_and(|category| categories.iter().any(|c| c == category)))
            .map(|(key, value)| (key.clone(), value.clone())).collect();
        if !remaining.is_empty() {
            let _ = fs::create_dir_all(mc_dir);
            let options = mc_dir.join("options.txt");
            let current = fs::read_to_string(&options).unwrap_or_default();
            let mut lines: Vec<String> = Vec::new();
            for line in current.lines() {
                match line.split_once(':') {
                    Some((key, _)) if remaining.contains_key(key) => { let value = remaining.remove(key).unwrap_or_default(); lines.push(format!("{key}:{value}")); }
                    _ => lines.push(line.to_string()),
                }
            }
            for (key, value) in remaining { lines.push(format!("{key}:{value}")); }
            match fs::write(&options, lines.join("\n") + "\n") {
                Ok(()) => log_info(app, "Minecraft-Einstellungen aus anderen Instanzen übernommen."),
                Err(error) => log_error(app, format!("Einstellungen konnten nicht abgeglichen werden: {error}")),
            }
        }
    }
    if categories.iter().any(|c| c == "servers") {
        let source = shared.join("synced-servers.dat");
        let target = mc_dir.join("servers.dat");
        if source.is_file() {
            if target.is_file() {
                let backup = mc_dir.join("servers.dat_vor_abgleich");
                if !backup.exists() { let _ = fs::copy(&target, &backup); }
            }
            let _ = fs::create_dir_all(mc_dir);
            if fs::copy(&source, &target).is_ok() { log_info(app, "Serverliste aus anderen Instanzen übernommen."); }
        }
    }
}

/// Nach dem Spielen: geänderte Optionen (und Serverliste) für andere Instanzen merken.
pub(crate) fn sync_options_after_exit(app: &tauri::AppHandle, mc_dir: &Path, version: &str, enabled: bool) {
    if !enabled { return; }
    let categories = sync_categories(app);
    if categories.is_empty() { return; }
    let Ok(shared) = shared_minecraft_dir(app) else { return; };
    let _ = fs::create_dir_all(&shared);
    let mut master = read_sync_master(&shared);
    let era = master.entry(sync_era(version).to_string()).or_default();
    let mut changed = false;
    for line in fs::read_to_string(mc_dir.join("options.txt")).unwrap_or_default().lines() {
        let Some((key, value)) = line.split_once(':') else { continue; };
        if option_category(key).is_some_and(|category| categories.iter().any(|c| c == category)) && era.get(key).map(String::as_str) != Some(value) {
            era.insert(key.to_string(), value.to_string());
            changed = true;
        }
    }
    if changed {
        if let Ok(data) = serde_json::to_vec_pretty(&master) { let _ = fs::write(shared.join("synced-options.json"), data); }
    }
    if categories.iter().any(|c| c == "servers") {
        let servers = mc_dir.join("servers.dat");
        if servers.is_file() { let _ = fs::copy(&servers, shared.join("synced-servers.dat")); }
    }
}
