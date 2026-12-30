//! Logdatei.

use crate::*;

/// Pfad zur Log-Datei (liegt im Config-Ordner der App)
pub(crate) fn log_file_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(modhaven_config_dir(app)?.join("modhaven.log"))
}

/// Schreibt eine Zeile in die Log-Datei. Fehler beim Schreiben werden stillschweigend ignoriert,
/// damit Logging selbst nie die App abstürzen lässt.
pub(crate) fn write_log(app: &tauri::AppHandle, level: &str, message: &str) {
    let Ok(path) = log_file_path(app) else { return; };
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| {
            let secs = d.as_secs();
            let hours = (secs / 3600) % 24;
            let minutes = (secs / 60) % 60;
            let seconds = secs % 60;
            format!("{hours:02}:{minutes:02}:{seconds:02}")
        })
        .unwrap_or_else(|_| "??:??:??".into());
    let line = format!("[{timestamp}] [{level}] {message}\n");
    if let Ok(mut file) = fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = file.write_all(line.as_bytes());
    }
}

pub(crate) fn log_info(app: &tauri::AppHandle, message: impl AsRef<str>) {
    write_log(app, "INFO", message.as_ref());
}

pub(crate) fn log_error(app: &tauri::AppHandle, message: impl AsRef<str>) {
    write_log(app, "ERROR", message.as_ref());
}

/// Schreibt eine Meldung der Oberfläche (Hinweis-Einblendungen) ins Log, damit auch verschwundene Fehler nachlesbar sind.
#[tauri::command]
pub(crate) fn log_ui_message(app: tauri::AppHandle, error: bool, message: String) {
    let message: String = message.chars().take(2000).collect();
    write_log(&app, if error { "ERROR" } else { "INFO" }, &format!("Meldung: {message}"));
}

fn instance_logs_dir(app: &tauri::AppHandle, instance_id: &str) -> Result<PathBuf, String> {
    Ok(instance_path(app, instance_id)?.join(".minecraft").join("logs"))
}

/// Log der Instanz (Minecraft-Datei `logs/latest.log`), die letzten ~1 MB; wird während des Spiels laufend neu gelesen.
#[tauri::command]
pub(crate) fn read_instance_log(app: tauri::AppHandle, instance_id: String) -> Result<String, String> {
    use std::io::{Read, Seek, SeekFrom};
    let path = instance_logs_dir(&app, &instance_id)?.join("latest.log");
    if !path.is_file() { return Ok(String::new()); }
    let mut file = fs::File::open(&path).map_err(|e| format!("Log konnte nicht gelesen werden: {e}"))?;
    let length = file.metadata().map_err(|e| e.to_string())?.len();
    const LIMIT: u64 = 1024 * 1024;
    if length > LIMIT { file.seek(SeekFrom::Start(length - LIMIT)).map_err(|e| e.to_string())?; }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(|e| format!("Log konnte nicht gelesen werden: {e}"))?;
    let text = String::from_utf8_lossy(&bytes).into_owned();
    Ok(if length > LIMIT { text.split_once('\n').map(|(_, rest)| rest.to_string()).unwrap_or(text) } else { text })
}

#[tauri::command]
pub(crate) fn get_instance_log_path(app: tauri::AppHandle, instance_id: String) -> Result<String, String> {
    Ok(strip_verbatim_prefix(instance_logs_dir(&app, &instance_id)?.join("latest.log")).to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn open_instance_log_folder(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let folder = instance_logs_dir(&app, &instance_id)?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(strip_verbatim_prefix(folder).to_string_lossy().to_string(), None::<&str>).map_err(|e| format!("Ordner konnte nicht geöffnet werden: {e}"))
}

#[tauri::command]
pub(crate) fn get_log_path(app: tauri::AppHandle) -> Result<String, String> {
    log_file_path(&app).map(|p| strip_verbatim_prefix(p).to_string_lossy().into_owned())
}

#[tauri::command]
pub(crate) fn open_log_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let file = log_file_path(&app)?;
    let folder = file.parent().map(Path::to_path_buf).ok_or("Log-Ordner nicht gefunden.")?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(strip_verbatim_prefix(folder).to_string_lossy().to_string(), None::<&str>).map_err(|e| format!("Ordner konnte nicht geöffnet werden: {e}"))
}

#[tauri::command]
pub(crate) fn read_log(app: tauri::AppHandle) -> Result<String, String> {
    let path = log_file_path(&app)?;
    if !path.is_file() {
        return Ok(String::new());
    }
    fs::read_to_string(&path).map_err(|e| format!("Log konnte nicht gelesen werden: {e}"))
}

#[tauri::command]
pub(crate) fn clear_log(app: tauri::AppHandle) -> Result<(), String> {
    let path = log_file_path(&app)?;
    if path.exists() {
        fs::write(&path, "").map_err(|e| format!("Log konnte nicht geleert werden: {e}"))?;
    }
    Ok(())
}
