//! Einstellungen (modhaven-settings.json), Oberflächensprache, globale Starteinstellungen.

use crate::*;

/// Fasst die frueheren Einzeldateien (storage-root.txt, java-folder.txt, launch-settings.json)
/// zu modhaven-settings.json zusammen und loescht sie danach.
pub(crate) fn migrate_settings(config: &Path) {
    let read_text = |name: &str| fs::read_to_string(config.join(name)).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let mut map = serde_json::Map::new();
    map.insert("storageRoot".into(), Value::String(read_text("storage-root.txt").unwrap_or_default()));
    map.insert("javaFolder".into(), Value::String(read_text("java-folder.txt").unwrap_or_default()));
    if let Some(launch) = fs::read(config.join("launch-settings.json")).ok().and_then(|d| serde_json::from_slice::<Value>(&d).ok()) {
        map.insert("launch".into(), launch);
    }
    let Ok(bytes) = serde_json::to_vec_pretty(&Value::Object(map)) else { return; };
    if fs::write(config.join("modhaven-settings.json"), bytes).is_ok() {
        for name in ["storage-root.txt", "java-folder.txt", "launch-settings.json"] { let _ = fs::remove_file(config.join(name)); }
    }
}

pub(crate) fn settings_file(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(modhaven_config_dir(app)?.join("modhaven-settings.json")) }

pub(crate) fn settings_read(app: &tauri::AppHandle) -> serde_json::Map<String, Value> {
    settings_file(app).ok()
        .and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .and_then(|value| match value { Value::Object(map) => Some(map), _ => None })
        .unwrap_or_default()
}

pub(crate) fn settings_text(app: &tauri::AppHandle, key: &str) -> Option<String> {
    settings_read(app).get(key).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .map(|s| strip_verbatim_prefix(PathBuf::from(s)).to_string_lossy().to_string())
}

pub(crate) fn settings_set(app: &tauri::AppHandle, key: &str, value: Value) -> Result<(), String> {
    let mut map = settings_read(app);
    let value = match value { Value::String(text) => Value::String(strip_verbatim_prefix(PathBuf::from(text)).to_string_lossy().to_string()), other => other };
    map.insert(key.to_string(), value);
    fs::write(settings_file(app)?, serde_json::to_vec_pretty(&Value::Object(map)).map_err(|e| e.to_string())?).map_err(|e| format!("Einstellungen konnten nicht gespeichert werden: {e}"))
}

/// Oberflächensprache für Texte, die das Backend selbst erzeugt (0 = unbekannt, 1 = Deutsch, 2 = Englisch).
pub(crate) static UI_LANG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

pub(crate) fn system_is_german() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" { fn GetUserDefaultLocaleName(name: *mut u16, len: i32) -> i32; }
        let mut buffer = [0u16; 85];
        let length = unsafe { GetUserDefaultLocaleName(buffer.as_mut_ptr(), 85) };
        return length > 1 && String::from_utf16_lossy(&buffer[..(length as usize - 1)]).to_lowercase().starts_with("de");
    }
    #[cfg(not(windows))]
    {
        for key in ["LC_ALL", "LC_MESSAGES", "LANG"] {
            if let Ok(value) = std::env::var(key) { if !value.is_empty() { return value.to_lowercase().starts_with("de"); } }
        }
        false
    }
}

pub(crate) fn ui_german() -> bool {
    match UI_LANG.load(std::sync::atomic::Ordering::Relaxed) { 1 => true, 2 => false, _ => system_is_german() }
}

pub(crate) fn read_global_launch_settings(app: &tauri::AppHandle) -> Result<LaunchSettings, String> {
    match settings_read(app).get("launch") {
        Some(value) if !value.is_null() => serde_json::from_value(value.clone()).map_err(|e| format!("Globale Startoptionen sind ungültig: {e}")),
        _ => Ok(LaunchSettings::default()),
    }
}

/// Zerlegt eine Argumentzeile wie in der Shell: Leerzeichen trennen, "…" fasst zusammen.
pub(crate) fn split_arguments(line: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut has_token = false;
    for c in line.chars() {
        match c {
            '"' => { in_quotes = !in_quotes; has_token = true; }
            c if c.is_whitespace() && !in_quotes => { if has_token { result.push(std::mem::take(&mut current)); has_token = false; } }
            c => { current.push(c); has_token = true; }
        }
    }
    if has_token { result.push(current); }
    result
}

pub(crate) fn validate_launch_settings(settings: &LaunchSettings) -> Result<(), String> {
    for (name, value) in [("Vor-Befehl", &settings.pre_command), ("Nach-Befehl", &settings.post_command), ("Wrapper", &settings.wrapper_command)] {
        if value.len() > 16_384 { return Err(format!("{name} ist zu lang (maximal 16 KB).")); }
    }
    if settings.java_args.len() > 4096 { return Err("Die Java-Argumente sind zu lang (maximal 4096 Zeichen).".into()); }
    if settings.java_args.chars().any(|c| c.is_control() && c != '\t') { return Err("Die Java-Argumente enthalten ungültige Zeichen (keine Zeilenumbrüche).".into()); }
    if settings.environment_variables.len() > 128 { return Err("Es sind höchstens 128 Umgebungsvariablen erlaubt.".into()); }
    for (name, value) in &settings.environment_variables {
        let mut chars = name.chars();
        let valid_first = chars.next().is_some_and(|c| c.is_ascii_alphabetic() || c == '_');
        if !valid_first || !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') { return Err(format!("Ungültiger Name für eine Umgebungsvariable: {name}")); }
        if value.contains('\0') { return Err(format!("Der Wert von {name} enthält ein ungültiges Nullzeichen.")); }
        if value.len() > 16_384 { return Err(format!("Der Wert von {name} ist zu lang (maximal 16 KB).")); }
    }
    if !settings.wrapper_command.trim().is_empty() { parse_wrapper_command(&settings.wrapper_command)?; }
    Ok(())
}

#[tauri::command]
pub(crate) fn get_global_launch_settings(app: tauri::AppHandle) -> Result<LaunchSettings, String> { read_global_launch_settings(&app) }

#[tauri::command]
pub(crate) fn save_global_launch_settings(app: tauri::AppHandle, settings: LaunchSettings) -> Result<(), String> {
    validate_launch_settings(&settings)?;
    settings_set(&app, "launch", serde_json::to_value(&settings).map_err(|e| e.to_string())?)
}
