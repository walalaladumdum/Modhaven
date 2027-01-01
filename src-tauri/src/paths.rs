//! Speicherorte und Pfad-Hilfen.

use crate::*;

/// Mit --dir gewählter Datenordner (hat Vorrang vor dem portablen Modus).
pub(crate) static CLI_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Portabler Modus: Datei "portable.txt" neben der exe -> alle Daten in "Modhaven-Data" daneben.
/// Ein vorhandener Ordner "Modhaven-Daten" (bis 0.2.0) wird unverändert weiter benutzt.
pub(crate) fn portable_dir() -> Option<PathBuf> {
    if let Some(dir) = CLI_DIR.get() { return Some(dir.clone()); }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if !dir.join("portable.txt").is_file() { return None; }
    let old = dir.join("Modhaven-Daten");
    Some(if old.is_dir() { old } else { dir.join("Modhaven-Data") })
}

/// Datenordner (Instanzen, Java-Laufzeiten): normal AppData, portabel "Modhaven-Data".
pub(crate) fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    match portable_dir() {
        Some(dir) => { fs::create_dir_all(&dir).map_err(|e| e.to_string())?; Ok(dir) }
        None => app.path().app_data_dir().map_err(|e| e.to_string()),
    }
}

pub(crate) fn modhaven_config_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let config = match portable_dir() { Some(dir) => dir.join("config"), None => app.path().app_config_dir().map_err(|e| e.to_string())? };
    fs::create_dir_all(&config).map_err(|e| e.to_string())?;
    let legacy = data_dir(&app)?;
    let settings_exist = config.join("modhaven-settings.json").exists();
    if legacy != config {
        for name in ["microsoft-profile.json", "storage-root.txt"] {
            if name == "storage-root.txt" && settings_exist { continue; }
            let old = legacy.join(name); let new = config.join(name);
            if !new.exists() && old.is_file() { let _ = fs::copy(old, new); }
        }
    }
    if !settings_exist { migrate_settings(&config); }
    Ok(config)
}

/// Windows `\\?\`-Präfix entfernen. Java kann JARs und Natives mit diesem Präfix nicht laden
/// (`ClassNotFoundException`, obwohl die Datei im Classpath steht).
pub(crate) fn strip_windows_extended_prefix(value: &str) -> String {
    value.replace(r"\\?\UNC\", r"\\").replace(r"\\?\", "")
}

pub(crate) fn strip_windows_extended_path(path: &Path) -> PathBuf {
    PathBuf::from(strip_windows_extended_prefix(&path.to_string_lossy()))
}

/// Entfernt das Windows-Präfix \\?\ (Java-Programme und Installer kommen damit oft nicht zurecht).
pub(crate) fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

pub(crate) fn safe_component(value: &str) -> String {
    let mut result = value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect::<String>();
    while result.contains("--") { result = result.replace("--", "-"); }
    result.trim_matches('-').to_string()
}

pub(crate) fn instances_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let default_data = data_dir(&app)?;
    let root = settings_text(app, "storageRoot").map(PathBuf::from).unwrap_or(default_data);
    let path = root.join("instances");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

pub(crate) fn instance_path(app:&tauri::AppHandle,id:&str)->Result<PathBuf,String>{
    let root=instances_root(app)?;
    for entry in fs::read_dir(&root).map_err(|e|e.to_string())?.flatten(){
        let path=entry.path();
        if let Ok(bytes)=fs::read(path.join("modhaven-instance.json")){
            if let Ok(info)=serde_json::from_slice::<InstanceInfo>(&bytes){if info.id==id{return Ok(path);}}
        }
    }
    Err("Die Instanz wurde nicht gefunden.".into())
}

pub(crate) fn validate_folder_name(name:&str)->Result<(),String>{
    if name.trim().is_empty()||name=="."||name==".."||name.ends_with(' ')||name.ends_with('.')||name.chars().any(|c|c.is_control()||matches!(c,'<'|'>'|':'|'"'|'/'|'\\'|'|'|'?'|'*')){
        return Err("Der Name enthält Zeichen, die in einem Ordnernamen nicht erlaubt sind.".into());
    }
    let stem=name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){
        return Err("Dieser Name ist für einen Ordner reserviert.".into());
    }
    Ok(())
}
