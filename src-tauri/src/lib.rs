use futures_util::{join, stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashSet}, sync::{Mutex, OnceLock}, fs, io::{Cursor, Write}, path::{Path, PathBuf}, process::{Command, ExitStatus, Stdio}, time::{Instant, SystemTime, UNIX_EPOCH}};
use tauri::{Emitter, Manager};
use mc_launcher_core::{account::Account, auth::microsoft_account as msa, launcher::Launcher, install::InstallRequest, loader::{common::{LoaderSpec, LoaderVersion}}, command::builder::LaunchOptions};

const MICROSOFT_CLIENT_ID: &str = "aaa548d4-2e15-4914-bbd8-1a2afa11f10c";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthProfile { id: String, name: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftSkin { id: String, state: String, url: String, variant: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftCape { id: String, state: String, url: String, alias: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftCosmetics { skins: Vec<MinecraftSkin>, capes: Vec<MinecraftCape> }

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
struct LaunchSettings {
    pre_command: String,
    post_command: String,
    wrapper_command: String,
    environment_variables: BTreeMap<String, String>,
    hide_window_when_game_runs: bool,
    java_args: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus { client_id: String, profile: Option<AuthProfile>, connected: bool }

#[derive(Deserialize)]
struct DeviceCodeResponse { device_code: String, user_code: String, verification_uri: String, message: String, interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceLoginStart { device_code: String, user_code: String, verification_uri: String, message: String, interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceLoginPoll { status: String, profile: Option<AuthProfile> }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pack {
    source: String,
    id: String,
    slug: String,
    title: String,
    description: String,
    icon: String,
    url: String,
    downloads: u64,
    version: String,
    loader: String,
    score: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstalledMod {
    #[serde(default = "default_content_kind")]
    kind: String,
    source: String,
    id: String,
    title: String,
    file_name: String,
    url: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    version_label: String,
    #[serde(default)]
    icon: String,
    #[serde(default = "default_enabled")]
    enabled: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstanceInfo {
    id: String,
    name: String,
    version: String,
    loader: String,
    #[serde(default)]
    loader_version: String,
    #[serde(default)]
    project_id: String,
    #[serde(default)]
    pack_version_id: String,
    #[serde(default)]
    pack_version_label: String,
    #[serde(default)]
    pack_source: String,
    #[serde(default)]
    java_path: String,
    #[serde(default = "default_min_memory")]
    min_memory_mb: u32,
    #[serde(default = "default_max_memory")]
    max_memory_mb: u32,
    #[serde(default = "default_auto_memory")]
    auto_memory: bool,
    #[serde(default)]
    author_memory_mb: Option<u32>,
    source: String,
    path: String,
    mods: Vec<InstalledMod>,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    pre_command: String,
    #[serde(default)]
    post_command: String,
    #[serde(default)]
    wrapper_command: String,
    #[serde(default)]
    java_args: String,
    #[serde(default)]
    sync_options: bool,
    #[serde(default)]
    environment_variables: BTreeMap<String, String>,
    #[serde(default = "default_display_mode")]
    display_mode: String,
    #[serde(default = "default_window_width")]
    window_width: u32,
    #[serde(default = "default_window_height")]
    window_height: u32,
    #[serde(default)]
    play_time_seconds: u64,
}

fn default_enabled() -> bool { true }
fn default_min_memory() -> u32 { 1024 }
fn default_max_memory() -> u32 { 4096 }
fn default_auto_memory() -> bool { true }
fn default_display_mode() -> String { "default".into() }
fn default_window_width() -> u32 { 1280 }
fn default_window_height() -> u32 { 720 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SystemMemory { total_mb: u64, recommended_mb: u32, safe_max_mb: u32 }

#[cfg(target_os = "windows")]
fn total_physical_memory_bytes() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatusEx { length: u32, memory_load: u32, total_phys: u64, avail_phys: u64, total_page_file: u64, avail_page_file: u64, total_virtual: u64, avail_virtual: u64, avail_extended_virtual: u64 }
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32; }
    let mut status = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, memory_load: 0, total_phys: 0, avail_phys: 0, total_page_file: 0, avail_page_file: 0, total_virtual: 0, avail_virtual: 0, avail_extended_virtual: 0 };
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.total_phys)
}

#[cfg(target_os = "linux")]
fn total_physical_memory_bytes() -> Option<u64> {
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    line.split_whitespace().nth(1)?.parse::<u64>().ok()?.checked_mul(1024)
}

#[cfg(target_os = "macos")]
fn total_physical_memory_bytes() -> Option<u64> {
    use std::ffi::CString;
    let name = CString::new("hw.memsize").ok()?;
    let mut bytes = 0u64; let mut size = std::mem::size_of::<u64>();
    unsafe extern "C" { fn sysctlbyname(name: *const i8, oldp: *mut u8, oldlenp: *mut usize, newp: *mut u8, newlen: usize) -> i32; }
    (unsafe { sysctlbyname(name.as_ptr(), (&mut bytes as *mut u64).cast(), &mut size, std::ptr::null_mut(), 0) } == 0).then_some(bytes)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
fn total_physical_memory_bytes() -> Option<u64> { None }

fn recommended_memory_mb(total_mb: u64) -> u32 {
    4096u64.min(safe_memory_limit_mb(total_mb) as u64).max(1024) as u32
}

#[allow(dead_code)]
fn memory_for_mods_mb(mods: usize) -> u32 {
    match mods {
        0..=10 => 3072,
        11..=40 => 4096,
        41..=90 => 5120,
        91..=150 => 6144,
        151..=250 => 7168,
        _ => 8192,
    }
}

fn safe_memory_limit_mb(total_mb: u64) -> u32 {
    total_mb.saturating_sub(2048).min(total_mb.saturating_mul(3) / 4).max(1024) as u32
}

/// Uebernimmt die Autor-Empfehlung als maximalen Arbeitsspeicher (nie niedriger als der aktuelle Wert).
fn apply_author_memory(info: &mut InstanceInfo, recommended_mb: u32) {
    let safe = get_system_memory().safe_max_mb;
    let wanted = recommended_mb.min(safe).max(1024);
    if wanted > info.max_memory_mb { info.max_memory_mb = wanted; }
}

#[tauri::command]
fn get_system_memory() -> SystemMemory {
    let total_mb = total_physical_memory_bytes().unwrap_or(8 * 1024 * 1024 * 1024) / (1024 * 1024);
    SystemMemory { total_mb, recommended_mb: recommended_memory_mb(total_mb), safe_max_mb: safe_memory_limit_mb(total_mb) }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct JavaInstallation { path: String, version: String, major: u32 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackUpdate { instance_id: String, current_label: String, latest_label: String, game_version: String, loader: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackRelease {
    id: String,
    label: String,
    game_version: String,
    loader: String,
    loader_version: String,
    released_at: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoaderRelease {
    version: String,
    recommended: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftRelease { id: String, release_time: String }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentRelease { id: String, label: String, file_name: String }

fn default_content_kind() -> String { "mod".into() }

fn auth_entry() -> Result<keyring::Entry, String> { keyring::Entry::new("Modhaven", "microsoft-refresh-token").map_err(|e| e.to_string()) }

/// Mit --dir gewählter Datenordner (hat Vorrang vor dem portablen Modus).
static CLI_DIR: OnceLock<PathBuf> = OnceLock::new();

/// Portabler Modus: Datei "portable.txt" neben der exe -> alle Daten in "Modhaven-Daten" daneben.
fn portable_dir() -> Option<PathBuf> {
    if let Some(dir) = CLI_DIR.get() { return Some(dir.clone()); }
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?;
    if dir.join("portable.txt").is_file() { Some(dir.join("Modhaven-Daten")) } else { None }
}

/// Datenordner (Instanzen, Java-Laufzeiten): normal AppData, portabel "Modhaven-Daten".
fn data_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    match portable_dir() {
        Some(dir) => { fs::create_dir_all(&dir).map_err(|e| e.to_string())?; Ok(dir) }
        None => app.path().app_data_dir().map_err(|e| e.to_string()),
    }
}

fn modhaven_config_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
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

/// Fasst die frueheren Einzeldateien (storage-root.txt, java-folder.txt, launch-settings.json)
/// zu modhaven-settings.json zusammen und loescht sie danach.
fn migrate_settings(config: &Path) {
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

fn settings_file(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(modhaven_config_dir(app)?.join("modhaven-settings.json")) }

fn settings_read(app: &tauri::AppHandle) -> serde_json::Map<String, Value> {
    settings_file(app).ok()
        .and_then(|path| fs::read(path).ok())
        .and_then(|data| serde_json::from_slice::<Value>(&data).ok())
        .and_then(|value| match value { Value::Object(map) => Some(map), _ => None })
        .unwrap_or_default()
}

fn settings_text(app: &tauri::AppHandle, key: &str) -> Option<String> {
    settings_read(app).get(key).and_then(Value::as_str).map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
        .map(|s| strip_verbatim_prefix(PathBuf::from(s)).to_string_lossy().to_string())
}

fn settings_set(app: &tauri::AppHandle, key: &str, value: Value) -> Result<(), String> {
    let mut map = settings_read(app);
    let value = match value { Value::String(text) => Value::String(strip_verbatim_prefix(PathBuf::from(text)).to_string_lossy().to_string()), other => other };
    map.insert(key.to_string(), value);
    fs::write(settings_file(app)?, serde_json::to_vec_pretty(&Value::Object(map)).map_err(|e| e.to_string())?).map_err(|e| format!("Einstellungen konnten nicht gespeichert werden: {e}"))
}

/// Pfad zur Log-Datei (liegt im Config-Ordner der App)
fn log_file_path(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    Ok(modhaven_config_dir(app)?.join("modhaven.log"))
}

/// Schreibt eine Zeile in die Log-Datei. Fehler beim Schreiben werden stillschweigend ignoriert,
/// damit Logging selbst nie die App abstürzen lässt.
fn write_log(app: &tauri::AppHandle, level: &str, message: &str) {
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

fn log_info(app: &tauri::AppHandle, message: impl AsRef<str>) {
    write_log(app, "INFO", message.as_ref());
}

fn log_error(app: &tauri::AppHandle, message: impl AsRef<str>) {
    write_log(app, "ERROR", message.as_ref());
}

#[tauri::command]
fn get_log_path(app: tauri::AppHandle) -> Result<String, String> {
    log_file_path(&app).map(|p| strip_verbatim_prefix(p).to_string_lossy().into_owned())
}

#[tauri::command]
fn open_log_folder(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let file = log_file_path(&app)?;
    let folder = file.parent().map(Path::to_path_buf).ok_or("Log-Ordner nicht gefunden.")?;
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(strip_verbatim_prefix(folder).to_string_lossy().to_string(), None::<&str>).map_err(|e| format!("Ordner konnte nicht geöffnet werden: {e}"))
}

static PENDING_LINK: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Verarbeitet curseforge://install?addonId=...&fileId=...
fn handle_curseforge_link(app: &tauri::AppHandle, url: &str) {
    if !url.to_ascii_lowercase().starts_with("curseforge:") { return; }
    let query = url.split_once('?').map(|(_, q)| q).unwrap_or("");
    let value = |name: &str| query.split('&').filter_map(|pair| pair.split_once('=')).find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.trim().to_string()).unwrap_or_default();
    let addon = value("addonId");
    if addon.is_empty() || !addon.chars().all(|c| c.is_ascii_digit()) { return; }
    let file = value("fileId");
    if !file.chars().all(|c| c.is_ascii_digit()) { return; }
    if let Ok(mut pending) = PENDING_LINK.lock() { *pending = Some((addon, file)); }
    show_main_window(app);
    let _ = app.emit("curseforge-link", ());
}

#[tauri::command]
fn take_pending_link() -> Option<(String, String)> {
    PENDING_LINK.lock().ok().and_then(|mut pending| pending.take())
}

#[tauri::command]
async fn get_curseforge_pack(addon_id: String, curseforge_key: String) -> Result<Pack, String> {
    if curseforge_key.trim().is_empty() { return Err("Hinterlege zuerst deinen CurseForge-API-Key in den Einstellungen.".into()); }
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let response: Value = client.get(format!("https://api.curseforge.com/v1/mods/{addon_id}")).header("x-api-key", curseforge_key.trim()).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let hit = response.get("data").ok_or("CurseForge hat keine Daten geliefert.")?;
    if hit.get("classId").and_then(Value::as_u64) != Some(4471) { return Err("Dieser Link gehört nicht zu einem Modpack.".into()); }
    let index = hit.get("latestFilesIndexes").and_then(Value::as_array).and_then(|a| a.first()).cloned().unwrap_or(Value::Null);
    let loader = match index.get("modLoader").and_then(Value::as_u64).unwrap_or_default() { 1 => "Forge", 4 => "Fabric", 5 => "Quilt", 6 => "NeoForge", _ => "" }.to_string();
    Ok(Pack {
        source: "CurseForge".into(),
        id: addon_id,
        slug: text(hit, "slug"),
        title: text(hit, "name"),
        description: text(hit, "summary"),
        icon: text(hit.get("logo").unwrap_or(&Value::Null), "url"),
        url: text(hit.get("links").unwrap_or(&Value::Null), "websiteUrl"),
        downloads: number(hit, "downloadCount"),
        version: text(&index, "gameVersion"),
        loader,
        score: number(hit, "downloadCount"),
    })
}

static CLOSE_TO_TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(!cfg!(debug_assertions) && !cfg!(target_os = "linux"));
static FRONTEND_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
fn frontend_ready() {
    FRONTEND_READY.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled && !cfg!(debug_assertions), std::sync::atomic::Ordering::Relaxed);
}

/// Oberflächensprache für Texte, die das Backend selbst erzeugt (0 = unbekannt, 1 = Deutsch, 2 = Englisch).
static UI_LANG: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn system_is_german() -> bool {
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

fn ui_german() -> bool {
    match UI_LANG.load(std::sync::atomic::Ordering::Relaxed) { 1 => true, 2 => false, _ => system_is_german() }
}

struct TrayItems(tauri::menu::MenuItem<tauri::Wry>, tauri::menu::MenuItem<tauri::Wry>);

#[tauri::command]
fn set_tray_language(items: tauri::State<'_, TrayItems>, lang: String) {
    UI_LANG.store(if lang == "de" { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
    let (show, quit) = if lang == "de" { ("Modhaven öffnen", "Beenden") } else { ("Open Modhaven", "Quit") };
    let _ = items.0.set_text(show);
    let _ = items.1.set_text(quit);
}

const CLI_HELP: &str = "Modhaven - Minecraft-Launcher

Verwendung: modhaven [Optionen] [Modpack-Datei]

  -h, --help          Diese Hilfe anzeigen
  -V, --version       Version anzeigen
  -l, --launch NAME   Instanz (Name oder ID) direkt starten
  -w, --show NAME     Modhaven öffnen und die Instanz anzeigen
  -I, --import DATEI  Modpack (.mrpack oder .zip) oder curseforge://-Link importieren
  -d, --dir ORDNER    Eigenen Datenordner verwenden (getrennt von der normalen Installation)

Läuft Modhaven schon, wird der Befehl an das laufende Fenster weitergegeben.
Beispiel: modhaven --launch \"Meine Create-Welt\"
";

const CLI_HELP_EN: &str = "Modhaven - Minecraft launcher

Usage: modhaven [options] [modpack file]

  -h, --help          Show this help
  -V, --version       Show the version
  -l, --launch NAME   Launch an instance (name or ID) directly
  -w, --show NAME     Open Modhaven and show the instance
  -I, --import FILE   Import a modpack (.mrpack or .zip) or curseforge:// link
  -d, --dir FOLDER    Use a separate data folder (independent of the normal installation)

If Modhaven is already running, the command is passed on to the running window.
Example: modhaven --launch \"My Create world\"
";

fn cli_help() -> &'static str { if ui_german() { CLI_HELP } else { CLI_HELP_EN } }

#[derive(Default)]
struct CliArgs { help: bool, version: bool, launch: Option<String>, show: Option<String>, import: Vec<String>, dir: Option<String>, error: Option<String> }

fn parse_cli(args: &[String]) -> CliArgs {
    let mut cli = CliArgs::default();
    let mut index = 0;
    while index < args.len() {
        let arg = args[index].clone();
        index += 1;
        let (name, inline) = match arg.split_once('=') {
            Some((n, v)) if n.starts_with("--") => (n.to_string(), Some(v.to_string())),
            _ => (arg.clone(), None),
        };
        let takes_value = matches!(name.as_str(), "-l" | "--launch" | "-w" | "--show" | "-I" | "--import" | "-d" | "--dir");
        let mut value = None;
        if takes_value {
            value = match inline { Some(v) => Some(v), None => if index < args.len() { index += 1; Some(args[index - 1].clone()) } else { None } };
            if value.as_deref().map(str::is_empty).unwrap_or(true) { cli.error = Some(if ui_german() { format!("Zu {name} fehlt ein Wert.") } else { format!("{name} is missing a value.") }); continue; }
        }
        match name.as_str() {
            "-h" | "--help" => cli.help = true,
            "-V" | "--version" => cli.version = true,
            "-l" | "--launch" => cli.launch = value,
            "-w" | "--show" => cli.show = value,
            "-I" | "--import" => cli.import.extend(value),
            "-d" | "--dir" => cli.dir = value,
            other if other.starts_with('-') && other.len() > 1 => cli.error = Some(if ui_german() { format!("Unbekannte Option: {other}") } else { format!("Unknown option: {other}") }),
            other => { let lower = other.to_lowercase(); if lower.ends_with(".mrpack") || lower.ends_with(".zip") { cli.import.push(other.to_string()); } }
        }
    }
    cli
}

/// Gibt Text im Terminal aus (Windows: hängt sich dafür an die Konsole an, von der Modhaven gestartet wurde).
fn print_console(text: &str) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn AttachConsole(process_id: u32) -> i32;
            fn WriteConsoleW(console: *mut core::ffi::c_void, buffer: *const u16, length: u32, written: *mut u32, reserved: *const core::ffi::c_void) -> i32;
        }
        unsafe { AttachConsole(0xFFFF_FFFF); }
        // Als UTF-16 schreiben, damit Umlaute unabhängig von der Codepage der Konsole stimmen.
        if let Ok(console) = fs::OpenOptions::new().write(true).open("CONOUT$") {
            let wide: Vec<u16> = text.encode_utf16().collect();
            let mut written = 0u32;
            let ok = unsafe { WriteConsoleW(console.as_raw_handle(), wide.as_ptr(), wide.len() as u32, &mut written, std::ptr::null()) };
            if ok != 0 { return; }
        }
    }
    let _ = std::io::stdout().write_all(text.as_bytes());
}

static PENDING_CLI: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Merkt sich Befehle aus der Kommandozeile für die Oberfläche (Import, Anzeigen, Starten).
fn queue_cli(app: &tauri::AppHandle, cli: CliArgs, base: Option<&str>) {
    let quiet = quiet_launch(app, &cli);
    let mut any = false;
    if let Ok(mut pending) = PENDING_CLI.lock() {
        for path in cli.import {
            if path.to_ascii_lowercase().starts_with("curseforge:") { handle_curseforge_link(app, &path); continue; }
            let absolute = match base { Some(dir) if Path::new(&path).is_relative() => Path::new(dir).join(&path).to_string_lossy().to_string(), _ => path };
            pending.push(("import".into(), absolute)); any = true;
        }
        if let Some(value) = cli.show { pending.push(("show".into(), value)); any = true; }
        if let Some(value) = cli.launch { pending.push(("launch".into(), value)); any = true; }
    }
    if any { if !quiet { show_main_window(app); } let _ = app.emit("cli-action", ()); }
}

#[tauri::command]
fn take_cli_actions() -> Vec<(String, String)> {
    PENDING_CLI.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default()
}

#[cfg(windows)]
fn write_shortcut(desktop: &Path, safe_name: &str, exe: &Path, instance_id: &str) -> Result<PathBuf, String> {
    use std::os::windows::process::CommandExt;
    let target = desktop.join(format!("Modhaven - {safe_name}.lnk"));
    let quote = |text: &str| text.replace('\'', "''");
    let mut arguments = format!("--launch \"{instance_id}\"");
    if let Some(dir) = CLI_DIR.get() { arguments.push_str(&format!(" --dir \"{}\"", dir.display())); }
    let folder = exe.parent().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
    let script = format!(
        "$s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}');$s.TargetPath='{}';$s.Arguments='{}';$s.WorkingDirectory='{}';$s.IconLocation='{},0';$s.Description='Minecraft-Instanz in Modhaven starten';$s.Save()",
        quote(&target.to_string_lossy()), quote(&exe.to_string_lossy()), quote(&arguments), quote(&folder), quote(&exe.to_string_lossy()));
    let status = Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", &script])
        .creation_flags(0x0800_0000).status().map_err(|e| format!("PowerShell konnte nicht gestartet werden: {e}"))?;
    if !status.success() { return Err("Die Verknüpfung konnte nicht erstellt werden.".into()); }
    Ok(target)
}

#[cfg(target_os = "linux")]
fn write_shortcut(desktop: &Path, safe_name: &str, exe: &Path, instance_id: &str) -> Result<PathBuf, String> {
    use std::os::unix::fs::PermissionsExt;
    let target = desktop.join(format!("Modhaven - {safe_name}.desktop"));
    let mut exec = format!("\"{}\" --launch \"{instance_id}\"", exe.display());
    if let Some(dir) = CLI_DIR.get() { exec.push_str(&format!(" --dir \"{}\"", dir.display())); }
    let content = format!("[Desktop Entry]\nType=Application\nName=Modhaven - {safe_name}\nComment=Minecraft-Instanz in Modhaven starten\nExec={exec}\nTerminal=false\nCategories=Game;\n");
    fs::write(&target, content).map_err(|e| e.to_string())?;
    let _ = fs::set_permissions(&target, fs::Permissions::from_mode(0o755));
    Ok(target)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn write_shortcut(_desktop: &Path, _safe_name: &str, _exe: &Path, _instance_id: &str) -> Result<PathBuf, String> {
    Err("Verknüpfungen werden auf diesem System noch nicht unterstützt.".into())
}

/// Legt auf dem Desktop eine Verknüpfung an, die die Instanz direkt startet (modhaven --launch ID).
#[tauri::command]
fn create_instance_shortcut(app: tauri::AppHandle, instance_id: String, instance_name: String) -> Result<String, String> {
    let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&desktop).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cleaned: String = instance_name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' }).collect();
    let safe_name = if cleaned.trim().is_empty() { "Instanz".to_string() } else { cleaned.trim().to_string() };
    let path = write_shortcut(&desktop, &safe_name, &exe, &instance_id)?;
    Ok(strip_verbatim_prefix(path).to_string_lossy().to_string())
}

/// Startet der Nutzer nur ein Modpack (--launch) und blendet Modhaven beim Spielen aus, bleibt das Fenster von Anfang an unsichtbar.
fn quiet_launch(app: &tauri::AppHandle, cli: &CliArgs) -> bool {
    cli.launch.is_some() && cli.show.is_none() && cli.import.is_empty()
        && read_global_launch_settings(app).map(|s| s.hide_window_when_game_runs).unwrap_or(false)
}

#[tauri::command]
fn show_window(app: tauri::AppHandle) { show_main_window(&app); }

fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

#[tauri::command]
fn read_log(app: tauri::AppHandle) -> Result<String, String> {
    let path = log_file_path(&app)?;
    if !path.is_file() {
        return Ok(String::new());
    }
    fs::read_to_string(&path).map_err(|e| format!("Log konnte nicht gelesen werden: {e}"))
}

#[tauri::command]
fn clear_log(app: tauri::AppHandle) -> Result<(), String> {
    let path = log_file_path(&app)?;
    if path.exists() {
        fs::write(&path, "").map_err(|e| format!("Log konnte nicht geleert werden: {e}"))?;
    }
    Ok(())
}
fn auth_profile_path(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(modhaven_config_dir(app)?.join("microsoft-profile.json")) }

fn read_global_launch_settings(app: &tauri::AppHandle) -> Result<LaunchSettings, String> {
    match settings_read(app).get("launch") {
        Some(value) if !value.is_null() => serde_json::from_value(value.clone()).map_err(|e| format!("Globale Startoptionen sind ungültig: {e}")),
        _ => Ok(LaunchSettings::default()),
    }
}

/// Zerlegt eine Argumentzeile wie in der Shell: Leerzeichen trennen, "…" fasst zusammen.
fn split_arguments(line: &str) -> Vec<String> {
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

fn validate_launch_settings(settings: &LaunchSettings) -> Result<(), String> {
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
fn get_global_launch_settings(app: tauri::AppHandle) -> Result<LaunchSettings, String> { read_global_launch_settings(&app) }

#[tauri::command]
fn save_global_launch_settings(app: tauri::AppHandle, settings: LaunchSettings) -> Result<(), String> {
    validate_launch_settings(&settings)?;
    settings_set(&app, "launch", serde_json::to_value(&settings).map_err(|e| e.to_string())?)
}

#[tauri::command]
fn get_auth_status(app: tauri::AppHandle) -> Result<AuthStatus, String> {
    let client_id=MICROSOFT_CLIENT_ID.to_string();
    let profile=fs::read(auth_profile_path(&app)?).ok().and_then(|data|serde_json::from_slice(&data).ok());
    let connected=auth_entry().ok().and_then(|entry|entry.get_password().ok()).is_some();
    Ok(AuthStatus{client_id,profile,connected})
}

#[tauri::command]
async fn start_microsoft_login(app: tauri::AppHandle) -> Result<DeviceLoginStart, String> {
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Bitte richte zuerst deine Microsoft-App-ID ein.".into());}
    let response=reqwest::Client::new().post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id",client_id.trim()),("scope","XboxLive.signin offline_access")]).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    let data:DeviceCodeResponse=response.json().await.map_err(|e|e.to_string())?;
    Ok(DeviceLoginStart{device_code:data.device_code,user_code:data.user_code,verification_uri:data.verification_uri,message:data.message,interval:data.interval.max(3)})
}

#[tauri::command]
async fn poll_microsoft_login(app: tauri::AppHandle, device_code: String) -> Result<DeviceLoginPoll, String> {
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Die Microsoft-App-ID fehlt.".into());}
    let client=reqwest::Client::new();
    let response=client.post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token").form(&[("grant_type","urn:ietf:params:oauth:grant-type:device_code"),("client_id",client_id.trim()),("device_code",device_code.as_str())]).send().await.map_err(|e|e.to_string())?;
    let status=response.status(); let token:Value=response.json().await.map_err(|e|e.to_string())?;
    if !status.is_success() { let error=text(&token,"error"); if error=="authorization_pending"||error=="slow_down" {return Ok(DeviceLoginPoll{status:"pending".into(),profile:None});} if error=="authorization_declined"||error=="expired_token" {return Err("Die Anmeldung wurde abgebrochen oder der Code ist abgelaufen. Bitte starte sie erneut.".into());} return Err(format!("Microsoft-Anmeldung fehlgeschlagen: {}",text(&token,"error_description"))); }
    let oauth_access=text(&token,"access_token"); let refresh=text(&token,"refresh_token");
    let xbl=msa::authenticate_with_xbl(&oauth_access).map_err(|e|format!("Xbox-Anmeldung fehlgeschlagen: {e}"))?;
    let userhash=xbl.display_claims.xui.first().ok_or("Microsoft hat kein Xbox-Profil zurückgegeben.")?.uhs.clone();
    let xsts=msa::authenticate_with_xsts(&xbl.token).map_err(|e|format!("Xbox-Anmeldung fehlgeschlagen: {e}"))?;
    let minecraft=msa::authenticate_with_minecraft(&userhash,&xsts.token).map_err(|e|format!("Minecraft-Anmeldung fehlgeschlagen: {e}"))?;
    let profile=msa::get_profile(&minecraft.access_token).map_err(|e|format!("Minecraft-Profil konnte nicht geladen werden: {e}"))?;
    let p=AuthProfile{id:profile.id,name:profile.name};
    auth_entry()?.set_password(&refresh).map_err(|e|format!("Anmeldedaten konnten nicht im System-Schlüsselspeicher gespeichert werden: {e}"))?;
    fs::write(auth_profile_path(&app)?,serde_json::to_vec(&p).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(DeviceLoginPoll{status:"complete".into(),profile:Some(p)})
}

#[tauri::command]
fn sign_out_microsoft(app: tauri::AppHandle) -> Result<(), String> {
    match auth_entry()?.delete_credential(){Ok(())|Err(keyring::Error::NoEntry)=>{},Err(e)=>return Err(e.to_string())}
    let path=auth_profile_path(&app)?; if path.exists(){fs::remove_file(path).map_err(|e|e.to_string())?;} Ok(())
}

#[tauri::command]
async fn test_microsoft_login(app: tauri::AppHandle) -> Result<AuthProfile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let client_id=get_auth_status(app.clone())?.client_id;
        if client_id.trim().is_empty(){return Err("Die Microsoft-App-ID fehlt. Bitte richte sie erneut ein.".into());}
        let refresh=auth_entry()?.get_password().map_err(|_|"Kein Microsoft-Konto verbunden. Bitte melde dich erneut an.".to_string())?;
        let result=msa::complete_refresh(client_id.trim(),None,&refresh).map_err(|e|format!("Verbindungstest fehlgeschlagen: {e}"))?;
        if !result.refresh_token.is_empty(){auth_entry()?.set_password(&result.refresh_token).map_err(|e|format!("Microsoft-Token konnte nicht im Windows-Schlüsselspeicher erneuert werden: {e}"))?;}
        let profile=AuthProfile{id:result.id,name:result.name};
        fs::write(auth_profile_path(&app)?,serde_json::to_vec(&profile).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        Ok(profile)
    }).await.map_err(|e|e.to_string())?
}

fn refresh_minecraft_session(app: &tauri::AppHandle) -> Result<mc_launcher_core::types::microsoft_types::CompleteLoginResponse, String> {
    let refresh = auth_entry()?.get_password().map_err(|_| "Kein Microsoft-Konto verbunden. Bitte melde dich erneut an.".to_string())?;
    let session = msa::complete_refresh(MICROSOFT_CLIENT_ID, None, &refresh).map_err(|e| format!("Minecraft-Anmeldung fehlgeschlagen: {e}"))?;
    if !session.refresh_token.is_empty() {
        auth_entry()?.set_password(&session.refresh_token).map_err(|e| format!("Anmeldedaten konnten nicht erneuert werden: {e}"))?;
    }
    let profile = AuthProfile { id: session.id.clone(), name: session.name.clone() };
    fs::write(auth_profile_path(app)?, serde_json::to_vec(&profile).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(session)
}

#[tauri::command]
async fn get_minecraft_cosmetics(app: tauri::AppHandle) -> Result<MinecraftCosmetics, String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    Ok(MinecraftCosmetics {
        skins: session.skins.into_iter().map(|skin| MinecraftSkin { id: skin.id, state: skin.state, url: skin.url, variant: skin.variant }).collect(),
        capes: session.capes.into_iter().map(|cape| MinecraftCape { id: cape.id, state: cape.state, url: cape.url, alias: cape.alias }).collect(),
    })
}

#[tauri::command]
async fn upload_minecraft_skin(app: tauri::AppHandle, skin_path: String, variant: String) -> Result<(), String> {
    let variant = variant.to_lowercase();
    if variant != "classic" && variant != "slim" { return Err("Bitte wähle das Steve- oder Alex-Modell aus.".into()); }
    let bytes = fs::read(&skin_path).map_err(|e| format!("Skin-Datei konnte nicht gelesen werden: {e}"))?;
    if bytes.len() > 2 * 1024 * 1024 { return Err("Die Skin-PNG darf höchstens 2 MB groß sein.".into()); }
    if bytes.len() < 24 || bytes.get(..8) != Some(&b"\x89PNG\r\n\x1a\n"[..]) { return Err("Bitte wähle eine gültige PNG-Skin-Datei aus.".into()); }
    let width = u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    if width != 64 || (height != 64 && height != 32) { return Err("Minecraft-Skins müssen 64 × 64 oder 64 × 32 Pixel groß sein.".into()); }
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    let boundary = format!("----ModhavenSkin{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    let mut body = Vec::with_capacity(bytes.len() + 256);
    write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").map_err(|e| e.to_string())?;
    body.extend_from_slice(&bytes);
    write!(body, "\r\n--{boundary}--\r\n").map_err(|e| e.to_string())?;
    let response = reqwest::Client::new().post("https://api.minecraftservices.com/minecraft/profile/skins")
        .bearer_auth(session.access_token).header(reqwest::header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .body(body).send().await.map_err(|e| format!("Skin konnte nicht hochgeladen werden: {e}"))?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            401 | 403 => "Minecraft hat die Skin-Änderung abgelehnt. Bitte prüfe die Anmeldung und versuche es erneut.".to_string(),
            status => format!("Minecraft konnte den Skin nicht speichern (HTTP {status})."),
        });
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SkinEntry { id: String, name: String, variant: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SkinLibraryItem { id: String, name: String, variant: String, data_url: String }

fn skin_library_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = modhaven_config_dir(app)?.join("skins");
    fs::create_dir_all(&dir).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))?;
    Ok(dir)
}

fn skin_library_read(app: &tauri::AppHandle) -> Result<Vec<SkinEntry>, String> {
    let file = skin_library_dir(app)?.join("library.json");
    Ok(fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default())
}

fn skin_library_write(app: &tauri::AppHandle, entries: &[SkinEntry]) -> Result<(), String> {
    let file = skin_library_dir(app)?.join("library.json");
    fs::write(file, serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))
}

fn skin_clean_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() { fallback.to_string() } else { cleaned }
}

fn skin_valid_variant(variant: &str) -> Result<String, String> {
    let variant = variant.to_lowercase();
    if variant == "classic" || variant == "slim" { Ok(variant) } else { Err("Bitte wähle das Steve- oder Alex-Modell aus.".into()) }
}

fn skin_validate_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > 2 * 1024 * 1024 { return Err("Die Skin-PNG darf höchstens 2 MB groß sein.".into()); }
    if bytes.len() < 24 || bytes.get(..8) != Some(&b"\x89PNG\r\n\x1a\n"[..]) { return Err("Bitte wähle eine gültige PNG-Skin-Datei aus.".into()); }
    let width = u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    if width != 64 || (height != 64 && height != 32) { return Err("Minecraft-Skins müssen 64 × 64 oder 64 × 32 Pixel groß sein.".into()); }
    Ok(())
}

fn skin_id_ok(id: &str) -> bool { !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric()) }

fn skin_item(dir: &Path, entry: &SkinEntry) -> Option<SkinLibraryItem> {
    let bytes = fs::read(dir.join(format!("{}.png", entry.id))).ok()?;
    Some(SkinLibraryItem { id: entry.id.clone(), name: entry.name.clone(), variant: entry.variant.clone(), data_url: format!("data:image/png;base64,{}", encode_base64(&bytes)) })
}

fn skin_store(app: &tauri::AppHandle, bytes: Vec<u8>, name: &str, fallback: &str, variant: &str) -> Result<SkinLibraryItem, String> {
    skin_validate_png(&bytes)?;
    let variant = skin_valid_variant(variant)?;
    let dir = skin_library_dir(app)?;
    let mut entries = skin_library_read(app)?;
    for entry in &entries {
        if entry.variant == variant {
            if let Ok(existing) = fs::read(dir.join(format!("{}.png", entry.id))) {
                if existing == bytes { return skin_item(&dir, entry).ok_or_else(|| "Skin konnte nicht gelesen werden.".to_string()); }
            }
        }
    }
    let id = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    fs::write(dir.join(format!("{id}.png")), &bytes).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))?;
    let entry = SkinEntry { id, name: skin_clean_name(name, fallback), variant };
    entries.push(entry.clone());
    skin_library_write(app, &entries)?;
    skin_item(&dir, &entry).ok_or_else(|| "Skin konnte nicht gelesen werden.".to_string())
}

#[tauri::command]
fn skin_library_list(app: tauri::AppHandle) -> Result<Vec<SkinLibraryItem>, String> {
    let dir = skin_library_dir(&app)?;
    Ok(skin_library_read(&app)?.iter().filter_map(|entry| skin_item(&dir, entry)).collect())
}

#[tauri::command]
fn skin_library_add(app: tauri::AppHandle, path: String, name: String, variant: String) -> Result<SkinLibraryItem, String> {
    let bytes = fs::read(&path).map_err(|e| format!("Skin-Datei konnte nicht gelesen werden: {e}"))?;
    let fallback = Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or("Skin").to_string();
    skin_store(&app, bytes, &name, &fallback, &variant)
}

#[tauri::command]
async fn skin_library_add_current(app: tauri::AppHandle, url: String, name: String, variant: String) -> Result<SkinLibraryItem, String> {
    let url = url.replacen("http://", "https://", 1);
    if !url.starts_with("https://textures.minecraft.net/") { return Err("Der Skin-Download ist nur von textures.minecraft.net erlaubt.".into()); }
    let response = reqwest::Client::new().get(&url).send().await.map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?
        .error_for_status().map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?;
    let bytes = response.bytes().await.map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?.to_vec();
    skin_store(&app, bytes, &name, "Aktueller Skin", &variant)
}

#[tauri::command]
fn skin_library_rename(app: tauri::AppHandle, id: String, name: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let mut entries = skin_library_read(&app)?;
    let entry = entries.iter_mut().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    entry.name = skin_clean_name(&name, &entry.name);
    skin_library_write(&app, &entries)
}

#[tauri::command]
fn skin_library_set_variant(app: tauri::AppHandle, id: String, variant: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let variant = skin_valid_variant(&variant)?;
    let mut entries = skin_library_read(&app)?;
    let entry = entries.iter_mut().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    entry.variant = variant;
    skin_library_write(&app, &entries)
}

#[tauri::command]
fn skin_library_delete(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let mut entries = skin_library_read(&app)?;
    entries.retain(|e| e.id != id);
    skin_library_write(&app, &entries)?;
    let _ = fs::remove_file(skin_library_dir(&app)?.join(format!("{id}.png")));
    Ok(())
}

#[tauri::command]
async fn skin_library_apply(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let entry = skin_library_read(&app)?.into_iter().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    let path = skin_library_dir(&app)?.join(format!("{}.png", entry.id));
    upload_minecraft_skin(app, path.to_string_lossy().to_string(), entry.variant).await
}

#[tauri::command]
async fn select_minecraft_cape(app: tauri::AppHandle, cape_id: String) -> Result<(), String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    if !session.capes.iter().any(|cape| cape.id == cape_id) { return Err("Dieses Cape gehört nicht zu diesem Minecraft-Konto.".into()); }
    let response = reqwest::Client::new().put("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(session.access_token).json(&serde_json::json!({"capeId": cape_id})).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Err(format!("Minecraft konnte das Cape nicht aktivieren (HTTP {}).", response.status().as_u16())); }
    Ok(())
}

#[tauri::command]
async fn hide_minecraft_cape(app: tauri::AppHandle) -> Result<(), String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    let response = reqwest::Client::new().delete("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(session.access_token).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Err(format!("Minecraft konnte das Cape nicht ausblenden (HTTP {}).", response.status().as_u16())); }
    Ok(())
}

/// Windows `\\?\`-Präfix entfernen. Java kann JARs und Natives mit diesem Präfix nicht laden
/// (`ClassNotFoundException`, obwohl die Datei im Classpath steht).
fn strip_windows_extended_prefix(value: &str) -> String {
    value.replace(r"\\?\UNC\", r"\\").replace(r"\\?\", "")
}

fn strip_windows_extended_path(path: &Path) -> PathBuf {
    PathBuf::from(strip_windows_extended_prefix(&path.to_string_lossy()))
}

fn required_java(version:&str)->u32 {
    let parts=version.split('.').filter_map(|v|v.parse::<u32>().ok()).collect::<Vec<_>>();
    let minor=parts.get(1).copied().unwrap_or(0); let patch=parts.get(2).copied().unwrap_or(0);
    if parts.first().copied().unwrap_or(1)>=26 {25} else if minor>=21 || (minor==20 && patch>=5) {21} else if minor>=18 {17} else if minor==17 {16} else {8}
}

/// Fallback-Namen der Mojang Java-Runtimes, falls die Version-JSON keine Komponente liefert.
/// Reihenfolge = bevorzugte Kandidaten (erster Treffer im Manifest gewinnt).
fn mojang_runtime_candidates(java_major: u32) -> &'static [&'static str] {
    match java_major {
        25.. => &["java-runtime-epsilon", "java-runtime-delta"],
        21..=24 => &["java-runtime-delta", "java-runtime-gamma"],
        17..=20 => &["java-runtime-gamma", "java-runtime-beta", "java-runtime-alpha"],
        16 => &["java-runtime-beta", "java-runtime-alpha", "java-runtime-gamma"],
        _ => &["jre-legacy", "java-runtime-alpha", "minecraft-java-exe"],
    }
}

/// Wählt einen existierenden Runtime-Namen aus dem Mojang-Manifest.
fn resolve_mojang_runtime_name(java_major: u32) -> Result<String, String> {
    let available = mc_launcher_core::runtime::get_jvm_runtimes()
        .map_err(|e| format!("Mojang Java-Runtime-Liste konnte nicht geladen werden: {e}"))?;
    for candidate in mojang_runtime_candidates(java_major) {
        if available.iter().any(|name| name == candidate) {
            return Ok((*candidate).to_string());
        }
    }
    // Letzter Fallback: irgendeine Runtime, deren Name zur Major-Version passt
    if let Some(name) = available.into_iter().find(|n| n.contains("delta") && java_major >= 21
        || n.contains("gamma") && java_major >= 17
        || n.contains("legacy") && java_major <= 8)
    {
        return Ok(name);
    }
    Err(format!(
        "Keine passende Mojang-Java-Runtime für Java {java_major} gefunden. Installiere bitte Java {java_major} manuell (z. B. Eclipse Temurin) und wähle den Pfad in den Instanz-Einstellungen."
    ))
}

/// Sucht unterhalb von `dir` nach Java-Installationen (Ordner mit bin/java[.exe]).
fn collect_java_executables(dir: &Path, depth: u32, visited: &mut usize, out: &mut Vec<PathBuf>) {
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    let direct = dir.join("bin").join(name);
    if direct.is_file() { out.push(direct); return; }
    // Java 8 liegt oft unter <ordner>/jre/bin/java (z. B. Arch: /usr/lib/jvm/java-8-openjdk/jre/bin/java)
    let legacy = dir.join("jre").join("bin").join(name);
    if legacy.is_file() { out.push(legacy); return; }
    if depth == 0 || *visited > 300 { return; }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            *visited += 1;
            collect_java_executables(&entry.path(), depth - 1, visited, out);
        }
    }
}

fn java_installations_in(extra: Option<PathBuf>) -> Vec<JavaInstallation> {
    let executable = if cfg!(windows) { "where.exe" } else { "which" };
    let java_name = if cfg!(windows) { "java.exe" } else { "java" };
    let mut candidates = Command::new(executable).args(if cfg!(windows) { vec![java_name] } else { vec!["-a", java_name] }).output().ok()
        .filter(|output| output.status.success()).map(|output| String::from_utf8_lossy(&output.stdout).lines().map(PathBuf::from).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(home) = std::env::var_os("JAVA_HOME") { candidates.push(PathBuf::from(home).join("bin").join(java_name)); }
    // Globaler Java-Ordner und übliche Installationsorte
    let mut roots: Vec<(PathBuf, u32)> = Vec::new();
    if let Some(dir) = extra { roots.push((dir, 3)); }
    if cfg!(windows) {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(variable) {
                let base = PathBuf::from(base);
                for sub in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft", "Semeru", "AdoptOpenJDK"] { roots.push((base.join(sub), 1)); }
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let appdata = PathBuf::from(appdata);
            roots.push((appdata.join("ModrinthApp").join("meta").join("java_versions"), 1));
            roots.push((appdata.join(".minecraft").join("runtime"), 4));
        }
    } else {
        // Linux/macOS: Systemordner der Distributionen (Arch, Debian, Fedora, SDKMAN, IntelliJ, Launcher anderer Programme)
        for dir in ["/usr/lib/jvm", "/usr/lib64/jvm", "/usr/java", "/usr/local/java", "/opt/java", "/opt/jdk"] {
            roots.push((PathBuf::from(dir), 1));
        }
        if cfg!(target_os = "macos") { roots.push((PathBuf::from("/Library/Java/JavaVirtualMachines"), 3)); }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            for (sub, depth) in [(".sdkman/candidates/java", 1), (".jdks", 1), (".local/share/ModrinthApp/meta/java_versions", 1), (".local/share/PrismLauncher/java", 1), (".minecraft/runtime", 4)] {
                roots.push((home.join(sub), depth));
            }
        }
    }
    let mut visited = 0usize;
    for (root, depth) in roots { collect_java_executables(&root, depth, &mut visited, &mut candidates); }
    let mut found = Vec::new();
    for path in candidates {
        let path = if cfg!(windows) { path } else { fs::canonicalize(&path).unwrap_or(path) };
        let Some((raw, major)) = inspect_java(&path) else { continue; };
        let path_text = path.to_string_lossy().to_string();
        if found.iter().any(|entry: &JavaInstallation| entry.path.eq_ignore_ascii_case(&path_text)) { continue; }
        found.push(JavaInstallation { path: path_text, version: raw.to_string(), major });
    }
    found.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    found
}

fn inspect_java(path: &Path) -> Option<(String, u32)> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<PathBuf, (String, u32)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(path).cloned()) { return Some(found); }
    let result = inspect_java_uncached(path)?;
    if let Ok(mut c) = cache.lock() { c.insert(path.to_path_buf(), result.clone()); }
    Some(result)
}

fn inspect_java_uncached(path: &Path) -> Option<(String, u32)> {
    let mut command = Command::new(path);
    command.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command.output().ok()?;
    if !output.status.success() { return None; }
    let version_text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let raw = version_text.split("version ").nth(1)?.trim().trim_start_matches(['"', '\'']).split(['"', '\'', ' ', '\r', '\n']).next()?;
    let parts = raw.split('.').collect::<Vec<_>>();
    let major = if parts.first() == Some(&"1") { parts.get(1) } else { parts.first() }?.parse::<u32>().ok()?;
    Some((raw.to_string(), major))
}

fn find_compatible_java(major:u32, extra: Option<PathBuf>)->Result<PathBuf,String>{
    // Kleinste ausreichende Version wählen (z. B. Java 17 für Minecraft 1.20.1, nicht Java 21).
    java_installations_in(extra).into_iter().filter(|java| java.major >= major).min_by_key(|java| java.major).map(|java| PathBuf::from(java.path))
        .ok_or_else(||format!("Für Minecraft wird Java {major} oder neuer benötigt. Es wurde keine passende systemweite Java-Installation gefunden."))
}

#[tauri::command]
fn get_java_installations(app: tauri::AppHandle) -> Vec<JavaInstallation> { java_installations_in(java_folder_path(&app)) }

#[tauri::command]
async fn launch_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch_instance_blocking(app,&instance_id)).await.map_err(|e|e.to_string())?
}

/// Gemeinsamer Ordner fuer libraries, assets und versions aller Instanzen
/// (neben dem Ordner "instances", also z. B. F:\Modhaven\shared).
fn shared_minecraft_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let instances = instances_root(app)?;
    let parent = instances.parent().ok_or_else(|| "Ungültiger Speicherort.".to_string())?;
    Ok(strip_verbatim_prefix(parent.join("shared")))
}

/// Verschiebt bereits heruntergeladene Dateien aus dem alten Instanz-Ordner in den
/// gemeinsamen Ordner. Doppelte Dateien (gleiche Größe) werden aus der Instanz entfernt.
fn adopt_into_shared_dir(app: &tauri::AppHandle, instance_mc: &Path, shared: &Path) {
    fn merge(src: &Path, dst: &Path, moved: &mut usize) {
        let Ok(entries) = fs::read_dir(src) else { return };
        let _ = fs::create_dir_all(dst);
        for entry in entries.flatten() {
            let from = entry.path();
            let to = dst.join(entry.file_name());
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                merge(&from, &to, moved);
                let _ = fs::remove_dir(&from);
            } else if kind.is_file() {
                if to.is_file() {
                    if let (Ok(a), Ok(b)) = (from.metadata(), to.metadata()) {
                        if a.len() == b.len() { let _ = fs::remove_file(&from); }
                    }
                } else if fs::rename(&from, &to).is_ok() || (fs::copy(&from, &to).is_ok() && fs::remove_file(&from).is_ok()) {
                    *moved += 1;
                }
            }
        }
    }
    let mut moved = 0usize;
    for name in ["libraries", "assets", "versions"] {
        let src = instance_mc.join(name);
        if src.is_dir() {
            merge(&src, &shared.join(name), &mut moved);
            let _ = fs::remove_dir(&src);
        }
    }
    if moved > 0 {
        log_info(app, format!("{moved} vorhandene Dateien in den gemeinsamen Ordner übernommen: {}", shared.display()));
    }
}

/// Verhindert, dass zwei gleichzeitig startende Instanzen dieselben Dateien parallel laden.
fn install_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct PackStats { mod_count: u32, mods_bytes: u64, overrides_bytes: u64 }

/// Liest die Mod-Liste eines Modpack-Archivs und ermittelt Anzahl und Gesamtgröße.
/// (Die Archivdatei selbst ist klein, die Mods stehen nur als Links darin.)
#[tauri::command]
async fn get_pack_stats(pack: Pack, selected_id: String, curseforge_key: String) -> Result<PackStats, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let url = pack_archive_url(&client, &pack, &curseforge_key, &selected_id).await?;
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|len| len > 250 * 1024 * 1024) {
        return Err("Das Pack-Archiv ist zu groß für eine schnelle Vorschau.".into());
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Pack-Archiv ist ungültig: {e}"))?;

    let mut mod_count = 0u32;
    let mut mods_bytes = 0u64;
    let mut file_ids: Vec<u64> = Vec::new();
    let mut overrides_dirs = vec!["overrides/".to_string(), "client-overrides/".to_string()];

    if pack.source == "Modrinth" {
        let index: Value = {
            let file = archive.by_name("modrinth.index.json").map_err(|_| "Das Archiv enthält keine lesbare Mod-Liste.".to_string())?;
            serde_json::from_reader(file).map_err(|e| e.to_string())?
        };
        for file in index.get("files").and_then(Value::as_array).into_iter().flatten() {
            let client_side = file.get("env").and_then(|e| e.get("client")).and_then(Value::as_str);
            if client_side == Some("unsupported") { continue; }
            mod_count += 1;
            mods_bytes = mods_bytes.saturating_add(file.get("fileSize").and_then(Value::as_u64).unwrap_or(0));
        }
    } else {
        let manifest: Value = {
            let file = archive.by_name("manifest.json").map_err(|_| "Das Archiv enthält keine lesbare Mod-Liste.".to_string())?;
            serde_json::from_reader(file).map_err(|e| e.to_string())?
        };
        let folder = manifest.get("overrides").and_then(Value::as_str).unwrap_or("overrides").trim_matches('/').to_string();
        overrides_dirs = vec![format!("{folder}/")];
        for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = file.get("fileID").and_then(Value::as_u64) { file_ids.push(id); }
        }
        mod_count = file_ids.len() as u32;
        for chunk in file_ids.chunks(400) {
            let response: Value = client.post("https://api.curseforge.com/v1/mods/files")
                .header("x-api-key", curseforge_key.trim())
                .json(&serde_json::json!({ "fileIds": chunk }))
                .send().await.map_err(|e| format!("CurseForge: {e}"))?
                .error_for_status().map_err(|e| format!("CurseForge: {e}"))?
                .json().await.map_err(|e| format!("CurseForge: {e}"))?;
            for file in response.get("data").and_then(Value::as_array).into_iter().flatten() {
                mods_bytes = mods_bytes.saturating_add(file.get("fileLength").and_then(Value::as_u64).unwrap_or(0));
            }
        }
    }

    let mut overrides_bytes = 0u64;
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(index) {
            if entry.is_file() && overrides_dirs.iter().any(|dir| entry.name().starts_with(dir.as_str())) {
                overrides_bytes = overrides_bytes.saturating_add(entry.size());
            }
        }
    }
    Ok(PackStats { mod_count, mods_bytes, overrides_bytes })
}

/// Belegter Speicherplatz einer Instanz (ohne den gemeinsamen Ordner).
#[tauri::command]
async fn get_instance_size(app: tauri::AppHandle, instance_id: String) -> Result<u64, String> {
    let base = instance_path(&app, &instance_id)?;
    tauri::async_runtime::spawn_blocking(move || {
        fn dir_size(path: &Path) -> u64 {
            let Ok(entries) = fs::read_dir(path) else { return 0 };
            entries.flatten().map(|entry| match entry.file_type() {
                Ok(kind) if kind.is_dir() => dir_size(&entry.path()),
                Ok(kind) if kind.is_file() => entry.metadata().map(|m| m.len()).unwrap_or(0),
                _ => 0,
            }).sum()
        }
        dir_size(&base)
    }).await.map_err(|e| e.to_string())
}

/// Löscht eine Instanz samt Ordner. Läuft sie gerade, wird abgebrochen.
#[tauri::command]
async fn delete_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    if running_instances().lock().map_err(|e| e.to_string())?.contains(&instance_id) {
        return Err("Diese Instanz läuft gerade. Beende Minecraft, bevor du sie löschst.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let root = instances_root(&app)?;
    let base_canonical = base.canonicalize().map_err(|e| e.to_string())?;
    let root_canonical = root.canonicalize().map_err(|e| e.to_string())?;
    if base_canonical.parent() != Some(root_canonical.as_path()) || !base.join("modhaven-instance.json").is_file() {
        let msg = "Der Instanz-Ordner liegt nicht direkt im Modhaven-Speicherort und wird aus Sicherheitsgründen nicht gelöscht.".to_string();
        log_error(&app, &msg);
        return Err(msg);
    }
    log_info(&app, format!("Instanz wird gelöscht: {}", base.display()));
    tauri::async_runtime::spawn_blocking(move || fs::remove_dir_all(&base))
        .await.map_err(|e| e.to_string())?
        .map_err(|e| format!("Die Instanz konnte nicht vollständig gelöscht werden: {e}"))?;
    log_info(&app, "Instanz gelöscht");
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportCandidate {
    path: String,
    name: String,
    launcher: String,
    version: String,
    loader: String,
    loader_version: String,
    mod_count: u32,
    guessed: bool,
}

/// Liest, mit welchem Modpack eine Instanz der CurseForge- oder Modrinth-App verknüpft ist (falls vermerkt).
fn read_pack_link(dir: &Path) -> Option<(String, String, String)> {
    let number = |value: Option<&Value>| value.and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).filter(|n| *n > 0);
    if let Ok(bytes) = fs::read(dir.join("minecraftinstance.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let modpack = value.get("installedModpack");
            let project = number(modpack.and_then(|m| m.get("addonID"))).or_else(|| number(value.get("projectID")));
            let file = number(modpack.and_then(|m| m.get("installedFile")).and_then(|f| f.get("id"))).or_else(|| number(value.get("fileID")));
            if let (Some(project), Some(file)) = (project, file) { return Some(("CurseForge".into(), project.to_string(), file.to_string())); }
        }
    }
    if let Ok(bytes) = fs::read(dir.join("profile.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let linked = value.get("metadata").and_then(|m| m.get("linked_data")).or_else(|| value.get("linked_data"));
            if let Some(linked) = linked {
                let project = text(linked, "project_id");
                let version = text(linked, "version_id");
                if !project.is_empty() && !version.is_empty() { return Some(("Modrinth".into(), project, version)); }
            }
        }
    }
    None
}

#[tauri::command]
fn link_instance_pack(app: tauri::AppHandle, instance_id: String, source: String, project_id: String, version_id: String, version_label: String) -> Result<InstanceInfo, String> {
    if !["Modrinth", "CurseForge"].contains(&source.as_str()) || project_id.trim().is_empty() || version_id.trim().is_empty() {
        return Err("Ungültige Modpack-Verknüpfung.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    info.pack_source = source;
    info.project_id = project_id.trim().to_string();
    info.pack_version_id = version_id.trim().to_string();
    info.pack_version_label = version_label.chars().filter(|c| !c.is_control()).take(120).collect();
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    log_info(&app, format!("Instanz mit Modpack verknüpft: {} → {} {}", info.name, info.pack_source, info.project_id));
    Ok(info)
}

fn count_jars(dir: &Path) -> u32 {
    fs::read_dir(dir).map(|entries| entries.flatten().filter(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.ends_with(".jar") || name.ends_with(".jar.disabled")
    }).count() as u32).unwrap_or(0)
}

/// Rät den Modloader anhand der Mod-Dateien (Fabric/Quilt/Forge/NeoForge).
fn guess_loader_from_mods(mods: &Path) -> String {
    let Ok(entries) = fs::read_dir(mods) else { return String::new() };
    let (mut fabric, mut quilt, mut forge, mut neoforge) = (0u32, 0u32, 0u32, 0u32);
    for entry in entries.flatten().take(80) {
        let path = entry.path();
        if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("jar")) { continue; }
        let Ok(file) = fs::File::open(&path) else { continue };
        let Ok(mut archive) = zip::ZipArchive::new(file) else { continue };
        if archive.by_name("fabric.mod.json").is_ok() { fabric += 1; }
        if archive.by_name("quilt.mod.json").is_ok() { quilt += 1; }
        if archive.by_name("META-INF/neoforge.mods.toml").is_ok() { neoforge += 1; }
        if archive.by_name("META-INF/mods.toml").is_ok() { forge += 1; }
    }
    let best = [("fabric", fabric), ("forge", forge), ("neoforge", neoforge), ("quilt", quilt)]
        .into_iter().max_by_key(|(_, count)| *count);
    match best { Some((name, count)) if count > 0 => name.to_string(), _ => String::new() }
}

fn read_curseforge_instance(dir: &Path) -> Option<ImportCandidate> {
    let value: Value = serde_json::from_slice(&fs::read(dir.join("minecraftinstance.json")).ok()?).ok()?;
    let folder_name = dir.file_name()?.to_string_lossy().to_string();
    let base = value.get("baseModLoader").unwrap_or(&Value::Null);
    let mut version = text(&value, "gameVersion");
    if version.is_empty() { version = text(base, "minecraftVersion"); }
    let (loader_name, mut loader_version) = parse_imported_loader(&text(base, "name"));
    // CurseForge hängt bei Fabric/Quilt die Minecraft-Version an ("0.15.11-1.20.1").
    let suffix = format!("-{version}");
    if !version.is_empty() && loader_version.ends_with(&suffix) {
        loader_version.truncate(loader_version.len() - suffix.len());
    }
    let name = text(&value, "name");
    Some(ImportCandidate {
        path: dir.to_string_lossy().to_string(),
        name: if name.trim().is_empty() { folder_name } else { name },
        launcher: "CurseForge".into(),
        version,
        loader: loader_name.to_ascii_lowercase(),
        loader_version,
        mod_count: count_jars(&dir.join("mods")),
        guessed: false,
    })
}

fn read_generic_instance(dir: &Path, launcher: &str) -> Option<ImportCandidate> {
    let looks_like_instance = ["mods", "saves", "config", "options.txt", "resourcepacks"].iter().any(|name| dir.join(name).exists());
    if !looks_like_instance { return None; }
    let loader = guess_loader_from_mods(&dir.join("mods"));
    Some(ImportCandidate {
        path: dir.to_string_lossy().to_string(),
        name: dir.file_name()?.to_string_lossy().to_string(),
        launcher: if launcher.is_empty() { "Ordner".into() } else { launcher.to_string() },
        version: String::new(),
        guessed: !loader.is_empty(),
        loader,
        loader_version: String::new(),
        mod_count: count_jars(&dir.join("mods")),
    })
}

fn classify_instance_dir(dir: &Path, launcher: &str) -> Option<ImportCandidate> {
    if dir.join("minecraftinstance.json").is_file() { read_curseforge_instance(dir) } else { read_generic_instance(dir, launcher) }
}

/// Sucht Instanzen der CurseForge-App und der Modrinth-App (Standardorte) sowie im angegebenen Ordner.
#[tauri::command]
fn find_importable_instances(app: tauri::AppHandle, search_path: String) -> Result<Vec<ImportCandidate>, String> {
    scan_importable(&app, &search_path)
}

fn scan_importable(app: &tauri::AppHandle, search_path: &str) -> Result<Vec<ImportCandidate>, String> {
    let own_root = instances_root(&app).ok().and_then(|p| p.canonicalize().ok());
    let mut roots: Vec<(PathBuf, &str)> = Vec::new();
    if let Ok(home) = app.path().home_dir() {
        roots.push((home.join("curseforge").join("minecraft").join("Instances"), "CurseForge"));
    }
    if let Ok(documents) = app.path().document_dir() {
        roots.push((documents.join("curseforge").join("minecraft").join("Instances"), "CurseForge"));
    }
    if let Ok(data) = app.path().data_dir() {
        roots.push((data.join("ModrinthApp").join("profiles"), "Modrinth App"));
        roots.push((data.join("com.modrinth.theseus").join("profiles"), "Modrinth App"));
    }
    let mut singles: Vec<PathBuf> = Vec::new();
    let search = search_path.trim();
    if !search.is_empty() {
        let chosen = PathBuf::from(search);
        for (sub, launcher) in [("profiles", "Modrinth App"), ("ModrinthApp/profiles", "Modrinth App"), ("Instances", "CurseForge"), ("minecraft/Instances", "CurseForge"), ("curseforge/minecraft/Instances", "CurseForge")] {
            let candidate = chosen.join(sub);
            if candidate.is_dir() { roots.push((candidate, launcher)); }
        }
        roots.push((chosen.clone(), ""));
        singles.push(chosen);
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<ImportCandidate> = Vec::new();
    let mut consider = |dir: &Path, launcher: &str, found: &mut Vec<ImportCandidate>| {
        let Ok(canonical) = dir.canonicalize() else { return };
        if own_root.as_ref().is_some_and(|own| canonical.starts_with(own)) { return; }
        if dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) { return; }
        if !seen.insert(canonical) { return; }
        if let Some(candidate) = classify_instance_dir(dir, launcher) { found.push(candidate); }
    };
    for single in &singles { consider(single, "", &mut found); }
    for (root, launcher) in &roots {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                consider(&entry.path(), launcher, &mut found);
            }
            if found.len() >= 200 { break; }
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(found)
}

/// Kopiert einen fremden Instanzordner nach `dst` und meldet den Fortschritt.
fn copy_instance_folder(app: &tauri::AppHandle, src: &Path, dst: &Path) -> Result<(), String> {
    const SKIP_TOP: [&str; 9] = ["minecraftinstance.json", "profile.json", ".curseclient", "logs", "crash-reports", "libraries", "assets", "versions", "natives"];
    fn collect(dir: &Path, relative: &Path, top: bool, files: &mut Vec<(PathBuf, u64)>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if top && SKIP_TOP.iter().any(|skip| name.eq_ignore_ascii_case(skip)) { continue; }
            let rel = relative.join(&name);
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => collect(&entry.path(), &rel, false, files),
                Ok(kind) if kind.is_file() => files.push((rel, entry.metadata().map(|m| m.len()).unwrap_or(0))),
                _ => {}
            }
        }
    }
    let mut files = Vec::new();
    collect(src, Path::new(""), true, &mut files);
    let total: u64 = files.iter().map(|(_, size)| *size).sum();
    let mut copied = 0u64;
    let mut last_emit: Option<Instant> = None;
    let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": 0u64, "total": total }));
    for (relative, size) in &files {
        let from = src.join(relative);
        let to = dst.join(relative);
        if let Some(parent) = to.parent() { fs::create_dir_all(parent).map_err(|e| format!("Ordner konnte nicht erstellt werden: {e}"))?; }
        fs::copy(&from, &to).map_err(|e| format!("Datei konnte nicht kopiert werden ({}): {e}", relative.display()))?;
        copied += *size;
        if last_emit.map_or(true, |t| t.elapsed().as_millis() >= 150) {
            last_emit = Some(Instant::now());
            let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": copied, "total": total }));
        }
    }
    let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": total, "total": total }));
    Ok(())
}

/// Importiert eine Instanz aus einem fremden Launcher-Ordner durch Kopieren (Original bleibt unverändert).
#[tauri::command]
async fn import_instance_folder(app: tauri::AppHandle, source_path: String, launcher: String, name: String, version: String, loader: String, loader_version: String) -> Result<InstanceInfo, String> {
    let source = PathBuf::from(source_path.trim());
    if !source.is_dir() { return Err("Der Quellordner wurde nicht gefunden.".into()); }
    if version.trim().is_empty() { return Err("Bitte wähle die Minecraft-Version der Instanz.".into()); }
    let source_canonical = source.canonicalize().map_err(|e| e.to_string())?;
    let root_canonical = instances_root(&app)?.canonicalize().map_err(|e| e.to_string())?;
    if source_canonical.starts_with(&root_canonical) { return Err("Dieser Ordner gehört bereits zu Modhaven.".into()); }
    if root_canonical.starts_with(&source_canonical) { return Err("Der Modhaven-Speicherort liegt in diesem Ordner. Wähle den Ordner der einzelnen Instanz.".into()); }

    let mut instance = create_instance(app.clone(), name, version, loader, loader_version)?;
    let base = PathBuf::from(&instance.path);
    log_info(&app, format!("Import aus {launcher}: {} → {}", source.display(), base.display()));
    let app_for_copy = app.clone();
    let destination = base.join(".minecraft");
    let source_for_copy = source.clone();
    let copy_result = tauri::async_runtime::spawn_blocking(move || copy_instance_folder(&app_for_copy, &source_for_copy, &destination))
        .await.map_err(|e| e.to_string())?;
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&base);
        log_error(&app, format!("Import fehlgeschlagen: {error}"));
        return Err(error);
    }
    let launcher_label: String = launcher.chars().filter(|c| !c.is_control()).take(40).collect();
    instance.source = format!("Importiert ({})", launcher_label.trim());
    if let Some((pack_source, project_id, version_id)) = read_pack_link(&source) {
        instance.pack_source = pack_source;
        instance.project_id = project_id;
        instance.pack_version_id = version_id;
    }
    let icon = match find_local_icon(&source) { Some(found) => Some(found), None => fetch_thumbnail_icon(&source).await };
    if let Some((bytes, ext)) = icon { store_instance_icon(&base, &mut instance, &bytes, &ext); }
    fs::write(base.join("modhaven-instance.json"), serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    // Mods einlesen (schreibt die Mod-Liste in die Instanzdatei)
    let _ = list_instance_mods_blocking(app.clone(), instance.id.clone());
    let imported: InstanceInfo = serde_json::from_slice(&fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    log_info(&app, format!("Import abgeschlossen: {}", imported.name));
    Ok(imported)
}

/// Meldet den Fortschritt einer Modpack-Installation an die Oberfläche.
/// stage: "link" | "archive" | "extract" | "mods"
fn emit_pack_progress(app: &tauri::AppHandle, stage: &str, message: &str, current: u64, total: u64) {
    let _ = app.emit("pack-install-progress", serde_json::json!({
        "stage": stage, "message": message, "current": current, "total": total
    }));
}

/// Sucht ein Icon im Quellordner (CurseForge: profileImage.png bzw. profileImagePath, sonst icon.png usw.).
fn find_local_icon(dir: &Path) -> Option<(Vec<u8>, String)> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(bytes) = fs::read(dir.join("minecraftinstance.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let configured = text(&value, "profileImagePath");
            if !configured.is_empty() {
                let path = PathBuf::from(&configured);
                paths.push(if path.is_absolute() { path } else { dir.join(path) });
            }
        }
    }
    for name in ["profileImage.png", "profileImage.jpg", "profileImage.jpeg", "icon.png", "icon.jpg", "icon.jpeg", "icon.webp", "logo.png", "instance-icon.png"] {
        paths.push(dir.join(name));
    }
    for path in paths {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") { continue; }
        if let Ok(bytes) = fs::read(&path) {
            if !bytes.is_empty() && bytes.len() <= 2 * 1024 * 1024 { return Some((bytes, ext)); }
        }
    }
    None
}

/// Lädt als Ersatz das Pack-Logo, das die CurseForge-App in minecraftinstance.json speichert.
async fn fetch_thumbnail_icon(dir: &Path) -> Option<(Vec<u8>, String)> {
    let value: Value = serde_json::from_slice(&fs::read(dir.join("minecraftinstance.json")).ok()?).ok()?;
    let url = text(value.get("installedModpack").unwrap_or(&Value::Null), "thumbnailUrl");
    if !url.starts_with("https://") { return None; }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3").timeout(std::time::Duration::from_secs(15)).build().ok()?;
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() { return None; }
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let ext = if content_type.contains("png") { "png" } else if content_type.contains("jpeg") || content_type.contains("jpg") { "jpg" } else if content_type.contains("webp") { "webp" }
        else {
            let lower = url.to_ascii_lowercase();
            if lower.ends_with(".png") { "png" } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if lower.ends_with(".webp") { "webp" } else { return None; }
        };
    let bytes = response.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 { return None; }
    Some((bytes.to_vec(), ext.to_string()))
}

fn store_instance_icon(base: &Path, info: &mut InstanceInfo, bytes: &[u8], ext: &str) {
    let mime = match ext { "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", _ => return };
    info.icon = format!("data:{mime};base64,{}", encode_base64(bytes));
    let _ = base;
}

/// Lädt fehlende Icons für bereits importierte Instanzen nach (Zuordnung über den Namen).
#[tauri::command]
async fn restore_import_icons(app: tauri::AppHandle, search_path: String) -> Result<Vec<InstanceInfo>, String> {
    let candidates = scan_importable(&app, &search_path)?;
    let root = instances_root(&app)?;
    let mut updated = Vec::new();
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        let base = entry.path();
        let manifest = base.join("modhaven-instance.json");
        let Ok(bytes) = fs::read(&manifest) else { continue };
        let Ok(mut info) = serde_json::from_slice::<InstanceInfo>(&bytes) else { continue };
        if !info.icon.is_empty() || !info.source.starts_with("Importiert") { continue; }
        let Some(candidate) = candidates.iter().find(|c| c.name.eq_ignore_ascii_case(&info.name)) else { continue };
        let source = PathBuf::from(&candidate.path);
        let icon = match find_local_icon(&source) { Some(found) => Some(found), None => fetch_thumbnail_icon(&source).await };
        let Some((icon_bytes, ext)) = icon else { continue };
        store_instance_icon(&base, &mut info, &icon_bytes, &ext);
        if let Ok(data) = serde_json::to_vec_pretty(&info) {
            if fs::write(&manifest, data).is_ok() { updated.push(info); }
        }
    }
    Ok(updated)
}

/// Öffnet den Spielordner (.minecraft) einer Instanz im Dateimanager.
#[tauri::command]
fn open_instance_folder(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let base = instance_path(&app, &instance_id)?;
    let folder = base.join(".minecraft");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(folder.to_string_lossy().to_string(), None::<&str>).map_err(|e| format!("Ordner konnte nicht geöffnet werden: {e}"))
}

/// Entfernt das Windows-Präfix \\?\ (Java-Programme und Installer kommen damit oft nicht zurecht).
fn strip_verbatim_prefix(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => path,
    }
}

/// Forge-Versionen heißen auf dem Maven-Server "<Minecraft>-<Forge>", z. B. "1.20.1-47.4.28".
/// Importierte Instanzen speichern oft nur "47.4.28".
fn normalize_forge_version(minecraft: &str, version: &str) -> String {
    let version = version.trim();
    if version.starts_with(&format!("{minecraft}-")) { version.to_string() } else { format!("{minecraft}-{version}") }
}

#[derive(Clone)]
struct CachedLogin { refresh: String, name: String, id: String, access_token: String, at: Instant }

fn login_cache() -> &'static Mutex<Option<CachedLogin>> {
    static CACHE: OnceLock<Mutex<Option<CachedLogin>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Globaler Java-Ordner (Einstellungen -> Java), gespeichert in modhaven-settings.json.
fn java_folder_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    settings_text(app, "javaFolder").map(PathBuf::from)
}

#[tauri::command]
fn get_java_folder(app: tauri::AppHandle) -> String {
    java_folder_path(&app).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

#[tauri::command]
fn set_java_folder(app: tauri::AppHandle, folder: String) -> Result<Vec<JavaInstallation>, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        settings_set(&app, "javaFolder", Value::String(String::new()))?;
    } else {
        if !Path::new(trimmed).is_dir() { return Err("Dieser Ordner existiert nicht.".into()); }
        settings_set(&app, "javaFolder", Value::String(trimmed.to_string()))?;
    }
    Ok(java_installations_in(java_folder_path(&app)))
}

fn running_instances() -> &'static Mutex<HashSet<String>> {
    static RUNNING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    RUNNING.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Anwendungs-ID aus dem Discord-Developer-Portal (öffentlich, kein Geheimnis).
const DISCORD_APP_ID: &str = "1582134344355418156";

struct DiscordState {
    client: Option<discord_rich_presence::DiscordIpcClient>,
    /// (Instanz-ID, Titelzeile, Statuszeile, Startzeit in Sekunden, Unix-Zeit)
    playing: Vec<(String, String, String, i64)>,
}
static DISCORD: Mutex<DiscordState> = Mutex::new(DiscordState { client: None, playing: Vec::new() });

fn discord_enabled(app: &tauri::AppHandle) -> bool {
    settings_read(app).get("discordRpc").and_then(Value::as_bool).unwrap_or(false)
}

/// Die Nachricht `SET_ACTIVITY`, so aufgebaut wie bei `pypresence` (läuft nachweislich auch unter Linux): Die Bibliothek
/// `discord-rich-presence` lässt `type`, `status_display_type` und `instance` weg, ein aktuelles Discord unter Linux
/// zeigte den Status dann nicht an.
fn discord_activity_payload(details: &str, status: &str, started: i64) -> Value {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": {
            "pid": std::process::id(),
            "activity": {
                "type": 0,
                "status_display_type": 0,
                "state": status,
                "details": details,
                "timestamps": { "start": started },
                "assets": { "large_image": "modhaven", "large_text": "Modhaven" },
                "instance": true
            }
        },
        "nonce": format!("modhaven-{nonce}")
    })
}

/// Zeigt die zuletzt gestartete laufende Instanz in Discord an – oder entfernt den Status.
fn discord_refresh(app: &tauri::AppHandle) {
    use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
    let enabled = discord_enabled(app);
    let Ok(mut state) = DISCORD.lock() else { return; };
    let Some((_, details, status, started)) = state.playing.last().cloned() else {
        if let Some(mut client) = state.client.take() { let _ = client.clear_activity(); let _ = client.close(); }
        return;
    };
    if !enabled {
        log_info(app, "Discord: Status ist in den Einstellungen ausgeschaltet.");
        if let Some(mut client) = state.client.take() { let _ = client.clear_activity(); let _ = client.close(); }
        return;
    }
    for attempt in 0..2 {
        if state.client.is_none() {
            let mut client = DiscordIpcClient::new(DISCORD_APP_ID);
            if let Err(error) = client.connect() { if attempt == 0 { log_info(app, format!("Discord ist nicht erreichbar – der Status wird nicht angezeigt. ({error})")); } return; }
            log_info(app, "Discord: Verbindung hergestellt.");
            state.client = Some(client);
        }
        let payload = discord_activity_payload(&details, &status, started);
        let result = state.client.as_mut().map(|client| client.send(payload, 1));
        match result {
            Some(Ok(())) => { log_info(app, "Discord: Status gesetzt."); return; }
            Some(Err(error)) => log_info(app, format!("Discord: Status konnte nicht gesetzt werden ({error}).")),
            None => {}
        }
        if let Some(mut client) = state.client.take() { let _ = client.close(); }
    }
}

fn discord_game_started(app: &tauri::AppHandle, id: &str, name: &str, version: &str, loader: &str) {
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let loader_name = { let mut chars = loader.chars(); match chars.next() { Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(), None => "Vanilla".to_string() } };
    if let Ok(mut state) = DISCORD.lock() {
        state.playing.retain(|entry| entry.0 != id);
        state.playing.push((id.to_string(), if ui_german() { format!("Spielt {name}") } else { format!("Playing {name}") }, format!("Minecraft {version} · {loader_name}"), started));
    }
    discord_refresh(app);
}

fn discord_game_stopped(app: &tauri::AppHandle, id: &str) {
    if let Ok(mut state) = DISCORD.lock() { state.playing.retain(|entry| entry.0 != id); }
    discord_refresh(app);
}

/// Ob „Beim Schließen im Tray weiterlaufen“ ohne eigene Wahl an sein soll: nicht unter GNOME, dessen Tray-Symbole
/// nur mit einer Erweiterung sichtbar sind (sonst käme man nicht mehr an das versteckte Fenster).
#[tauri::command]
fn close_to_tray_default() -> bool {
    #[cfg(target_os = "linux")]
    { !std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase().contains("GNOME") }
    #[cfg(not(target_os = "linux"))]
    { true }
}

#[tauri::command]
fn get_discord_rpc(app: tauri::AppHandle) -> bool { discord_enabled(&app) }

#[tauri::command]
fn set_discord_rpc(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    settings_set(&app, "discordRpc", Value::Bool(enabled))?;
    discord_refresh(&app);
    Ok(())
}

/// Gruppen von Minecraft-Optionen, die zwischen Instanzen abgeglichen werden können.
const SYNC_CATEGORIES: &[&str] = &["controls", "graphics", "sound", "language", "servers"];

fn option_category(key: &str) -> Option<&'static str> {
    if key.starts_with("key_") || matches!(key, "mouseSensitivity" | "invertYMouse" | "autoJump" | "toggleCrouch" | "toggleSprint" | "rawMouseInput" | "discreteMouseScroll" | "mouseWheelSensitivity" | "touchscreen") { return Some("controls"); }
    if key.starts_with("soundCategory_") { return Some("sound"); }
    if key == "lang" { return Some("language"); }
    if matches!(key, "renderDistance" | "simulationDistance" | "graphicsMode" | "fancyGraphics" | "ao" | "biomeBlendRadius" | "maxFps" | "enableVsync" | "guiScale" | "particles" | "entityShadows" | "entityDistanceScaling" | "renderClouds" | "mipmapLevels" | "bobView" | "viewBobbing" | "fov" | "gamma" | "screenEffectScale" | "fovEffectScale") { return Some("graphics"); }
    None
}

/// Vor Minecraft 1.13 speichern Tasten und manche Werte anders – es wird nur innerhalb derselben "Ära" abgeglichen.
fn sync_era(version: &str) -> &'static str {
    let mut parts = version.split('.');
    let major = parts.next().and_then(|v| v.parse::<u32>().ok());
    let minor = parts.next().and_then(|v| v.parse::<u32>().ok());
    if major == Some(1) && minor.is_some_and(|m| m < 13) { "legacy" } else { "modern" }
}

fn sync_categories(app: &tauri::AppHandle) -> Vec<String> {
    settings_read(app).get("optionsSync").and_then(|v| v.get("categories")).and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).map(str::to_string).collect()).unwrap_or_default()
}

#[tauri::command]
fn get_options_sync(app: tauri::AppHandle) -> Vec<String> { sync_categories(&app) }

#[tauri::command]
fn set_options_sync(app: tauri::AppHandle, categories: Vec<String>) -> Result<(), String> {
    if categories.iter().any(|c| !SYNC_CATEGORIES.contains(&c.as_str())) { return Err("Unbekannte Kategorie für den Abgleich.".into()); }
    settings_set(&app, "optionsSync", serde_json::json!({ "categories": categories }))
}

type SyncMaster = BTreeMap<String, BTreeMap<String, String>>;

fn read_sync_master(shared: &Path) -> SyncMaster {
    fs::read(shared.join("synced-options.json")).ok().and_then(|data| serde_json::from_slice(&data).ok()).unwrap_or_default()
}

/// Vor dem Start: gemeinsame Optionen (und Serverliste) in die Instanz übernehmen.
fn sync_options_before_launch(app: &tauri::AppHandle, mc_dir: &Path, version: &str, enabled: bool) {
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
fn sync_options_after_exit(app: &tauri::AppHandle, mc_dir: &Path, version: &str, enabled: bool) {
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

/// Prozess-IDs der laufenden Minecraft-Instanzen (zum Beenden hängender Spiele).
fn instance_pids() -> &'static Mutex<std::collections::HashMap<String, u32>> {
    static PIDS: OnceLock<Mutex<std::collections::HashMap<String, u32>>> = OnceLock::new();
    PIDS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Beendet eine laufende (z. B. hängende) Instanz sofort samt Unterprozessen.
#[tauri::command]
fn stop_instance(app: tauri::AppHandle, instance_id: String, force: bool) -> Result<(), String> {
    let pid = {
        let mut pids = instance_pids().lock().map_err(|e| e.to_string())?;
        let pid = *pids.get(&instance_id).ok_or("Diese Instanz läuft nicht (mehr).")?;
        if force { pids.remove(&instance_id); }
        pid
    };
    log_info(&app, format!("Instanz wird {} (Prozess {pid})", if force { "erzwungen beendet" } else { "sanft geschlossen" }));
    #[cfg(windows)]
    let result = {
        use std::os::windows::process::CommandExt;
        let mut arguments = vec!["/PID".to_string(), pid.to_string(), "/T".to_string()];
        if force { arguments.push("/F".to_string()); }
        Command::new("taskkill").args(&arguments).creation_flags(0x0800_0000).status()
    };
    #[cfg(not(windows))]
    let result = Command::new("kill").args([if force { "-KILL" } else { "-TERM" }, &pid.to_string()]).status();
    match result {
        Ok(status) if status.success() => Ok(()),
        other => {
            if force { if let Ok(mut pids) = instance_pids().lock() { pids.insert(instance_id, pid); } }
            Err(match other {
                Ok(_) if !force => "Minecraft ließ sich nicht sanft schließen.".to_string(),
                Ok(_) => "Der Prozess konnte nicht beendet werden.".to_string(),
                Err(e) => format!("Der Prozess konnte nicht beendet werden: {e}"),
            })
        }
    }
}

/// Meldet den Startzustand einer Instanz an die Oberfläche.
/// state: "starting" | "running" | "crashed" | "stopped" | "idle"
fn emit_launch_state(app: &tauri::AppHandle, id: &str, state: &str, message: &str, percent: Option<u8>) {
    let _ = app.emit("instance-launch-state", serde_json::json!({
        "instanceId": id, "state": state, "message": message, "percent": percent
    }));
}

/// Übersetzt Download-Fortschritt des Launcher-Kerns in Statusmeldungen.
fn launch_progress_reporter(app: tauri::AppHandle, id: String, title: &'static str) -> impl FnMut(mc_launcher_core::progress::ProgressEvent) {
    use mc_launcher_core::progress::ProgressEvent;
    let mut total = 0usize;
    let mut done = 0usize;
    let mut last_emit: Option<Instant> = None;
    move |event| match event {
        ProgressEvent::PlanStarted { total: t } => {
            total = t;
            done = 0;
            last_emit = None;
        }
        ProgressEvent::TaskSkipped { .. } | ProgressEvent::TaskFinished { .. } => {
            done += 1;
            let due = last_emit.map_or(true, |t| t.elapsed().as_millis() >= 150);
            if total > 1 && (done >= total || due) {
                last_emit = Some(Instant::now());
                let percent = ((done * 100) / total).min(100) as u8;
                emit_launch_state(&app, &id, "starting", &format!("{title} werden geladen … {done} / {total} Dateien"), Some(percent));
            }
        }
        _ => {}
    }
}

/// Meldet bei Microsoft an (oder nutzt den Zwischenspeicher im RAM).
/// Der Zugriffs-Token wird nur im Arbeitsspeicher gehalten (12 Stunden).
fn obtain_login(app: &tauri::AppHandle, launch_id: Option<&str>) -> Result<(String, String, String), String> {
    log_info(app, "Microsoft-Anmeldung wird geprüft …");
    let client_id = get_auth_status(app.clone())?.client_id;
    if client_id.trim().is_empty() {
        let msg = "Bitte richte zuerst deine Microsoft-App-ID ein.".to_string();
        log_error(app, &msg);
        return Err(msg);
    }
    let refresh = match auth_entry()?.get_password() {
        Ok(t) => t,
        Err(_) => {
            let msg = "Melde dich zuerst mit deinem Microsoft-Konto an.".to_string();
            log_error(app, &msg);
            return Err(msg);
        }
    };
    let cached_login = login_cache().lock().ok().and_then(|slot| slot.clone())
        .filter(|entry| entry.refresh == refresh && entry.at.elapsed().as_secs() < 43200);
    if let Some(entry) = cached_login {
        log_info(app, format!("Microsoft-Anmeldung aus Zwischenspeicher – Spieler: {}", entry.name));
        return Ok((entry.name, entry.id, entry.access_token));
    }
    let mut attempt = 0u32;
    let account_data = loop {
        match msa::complete_refresh(client_id.trim(), None, &refresh) {
            Ok(a) => { log_info(app, format!("Microsoft-Anmeldung OK – Spieler: {}", a.name)); break a; }
            Err(e) => {
                if e.to_string().contains("429") && attempt < 2 {
                    attempt += 1;
                    log_info(app, format!("Microsoft-Anmeldeserver ist überlastet (429) – neuer Versuch {attempt}/2 in 6 Sekunden …"));
                    if let Some(id) = launch_id {
                        emit_launch_state(app, id, "starting", "Schritt 1/5: Anmeldeserver ist überlastet – neuer Versuch …", None);
                    }
                    std::thread::sleep(std::time::Duration::from_secs(6));
                    continue;
                }
                let msg = format!("Microsoft-Anmeldung ist abgelaufen. Bitte melde dich erneut an. ({e})");
                log_error(app, &msg);
                return Err(msg);
            }
        }
    };
    if !account_data.refresh_token.is_empty() {
        if let Err(e) = auth_entry()?.set_password(&account_data.refresh_token) {
            log_error(app, format!("Token konnte nicht gespeichert werden: {e}"));
            return Err(format!("Microsoft-Token konnte nicht im Windows-Schlüsselspeicher erneuert werden: {e}"));
        }
    }
    if let Ok(mut slot) = login_cache().lock() {
        let stored_refresh = if account_data.refresh_token.is_empty() { refresh.clone() } else { account_data.refresh_token.clone() };
        *slot = Some(CachedLogin { refresh: stored_refresh, name: account_data.name.clone(), id: account_data.id.clone(), access_token: account_data.access_token.clone(), at: Instant::now() });
    }
    Ok((account_data.name, account_data.id, account_data.access_token))
}

/// Installiert Minecraft-Dateien und Modloader im Hintergrund, ohne zu starten.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockedMod { project_id: String, file_id: String, name: String, file_name: String, url: String, present: bool, fingerprint: u64, other_version: bool, kind: String }

fn read_blocked_mods(app: &tauri::AppHandle, instance_id: &str) -> Result<Vec<BlockedMod>, String> {
    let base = instance_path(app, instance_id)?;
    let data = match fs::read(base.join("modhaven-blocked-mods.json")) { Ok(d) => d, Err(_) => return Ok(Vec::new()) };
    let items: Vec<Value> = serde_json::from_slice(&data).unwrap_or_default();
    let registered: Vec<(String, String)> = fs::read(base.join("modhaven-instance.json")).ok()
        .and_then(|bytes| serde_json::from_slice::<InstanceInfo>(&bytes).ok())
        .map(|info| info.mods.iter().filter(|m| m.kind == "mod" && m.source == "CurseForge").map(|m| (m.id.clone(), m.version_id.clone())).collect())
        .unwrap_or_default();
    let needs_hashes = items.iter().any(|v| v.get("fingerprint").and_then(Value::as_u64).unwrap_or(0) != 0);
    let jar_fingerprints: Vec<u32> = if needs_hashes {
        ["mods", "resourcepacks", "shaderpacks"].iter().flat_map(|folder| fs::read_dir(base.join(".minecraft").join(folder)).map(|entries| entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("jar") || x.eq_ignore_ascii_case("zip"))).filter_map(|p| jar_fingerprint_cached(&p)).collect::<Vec<u32>>()).unwrap_or_default()).collect()
    } else { Vec::new() };
    Ok(items.iter().map(|v| {
        let file_name = text(v, "fileName");
        let project_id = text(v, "projectId");
        let file_id = text(v, "fileId");
        let fingerprint = v.get("fingerprint").and_then(Value::as_u64).unwrap_or(0);
        let kind = { let k = text(v, "kind"); if !k.is_empty() { k } else if file_name.to_ascii_lowercase().ends_with(".zip") { "resourcepack".to_string() } else { "mod".to_string() } };
        let by_name = !file_name.is_empty() && content_dir(&base, &kind).join(&file_name).is_file();
        let by_hash = fingerprint != 0 && jar_fingerprints.contains(&(fingerprint as u32));
        let by_registry = registered.iter().any(|(id, version)| *id == project_id && *version == file_id);
        let other_version = !by_name && !by_hash && !by_registry && registered.iter().any(|(id, _)| *id == project_id);
        BlockedMod { project_id, file_id, name: text(v, "name"), file_name, url: text(v, "url"), present: by_name || by_hash || by_registry, fingerprint, other_version, kind }
    }).collect())
}

#[tauri::command]
async fn get_blocked_mods(app: tauri::AppHandle, instance_id: String) -> Result<Vec<BlockedMod>, String> {
    tauri::async_runtime::spawn_blocking(move || read_blocked_mods(&app, &instance_id)).await.map_err(|e| e.to_string())?
}

/// Sucht gesperrte Mods im Downloads-Ordner (per Name, Fingerabdruck oder CurseForge-Abfrage)
/// und kopiert sie in den mods-Ordner der Instanz.
#[tauri::command]
async fn collect_blocked_mods(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Vec<BlockedMod>, String> {
    use std::collections::HashMap;
    static LOOKUP: OnceLock<Mutex<HashMap<u32, Option<(u64, u64, String)>>>> = OnceLock::new();
    let lookup = LOOKUP.get_or_init(|| Mutex::new(HashMap::new()));
    let list = read_blocked_mods(&app, &instance_id)?;
    if list.iter().all(|m| m.present) { return Ok(list); }
    let base = instance_path(&app, &instance_id)?;
    let mods_dir = base.join(".minecraft").join("mods");
    fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let Ok(downloads) = app.path().download_dir() else { return Ok(list); };

    let candidates: Vec<(String, PathBuf, u32)> = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&downloads) else { return out; };
        let week = std::time::Duration::from_secs(7 * 24 * 3600);
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().to_string();
            let lower_file = name.to_ascii_lowercase();
            if !path.is_file() || !(lower_file.ends_with(".jar") || lower_file.ends_with(".zip")) { continue; }
            let Ok(meta) = path.metadata() else { continue; };
            let recent = meta.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age < week);
            if meta.len() == 0 || !recent { continue; }
            if let Some(fingerprint) = jar_fingerprint_cached(&path) { out.push((name, path, fingerprint)); }
        }
        out
    }).await.map_err(|e| e.to_string())?;
    if candidates.is_empty() { return Ok(list); }

    let key = curseforge_key.trim().to_string();
    if !key.is_empty() {
        let unseen: Vec<u32> = {
            let cache = lookup.lock().map_err(|e| e.to_string())?;
            candidates.iter().map(|c| c.2).filter(|fp| !cache.contains_key(fp)).collect()
        };
        if !unseen.is_empty() {
            let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (blocked mods)").build().map_err(|e| e.to_string())?;
            if let Ok(resp) = client.post("https://api.curseforge.com/v1/fingerprints/432").header("x-api-key", &key).json(&serde_json::json!({ "fingerprints": unseen })).send().await {
                if let Ok(value) = resp.json::<Value>().await {
                    if value.get("data").is_some() {
                        let mut cache = lookup.lock().map_err(|e| e.to_string())?;
                        for fp in &unseen { cache.insert(*fp, None); }
                        for m in value.get("data").and_then(|d| d.get("exactMatches")).and_then(Value::as_array).cloned().unwrap_or_default() {
                            let file = m.get("file").cloned().unwrap_or(Value::Null);
                            if let (Some(fp), Some(mod_id), Some(file_id)) = (file.get("fileFingerprint").and_then(Value::as_u64), m.get("id").and_then(Value::as_u64), file.get("id").and_then(Value::as_u64)) {
                                cache.insert(fp as u32, Some((mod_id, file_id, text(&file, "fileName"))));
                            }
                        }
                    }
                }
            }
        }
    }

    let mut updates: Vec<(String, String, String)> = Vec::new();
    for item in list.iter().filter(|m| !m.present) {
        let wanted = item.file_name.to_lowercase();
        let stem = wanted.trim_end_matches(".jar").trim_end_matches(".zip").to_string();
        let by_api = candidates.iter().find_map(|c| {
            let cache = lookup.lock().ok()?;
            match cache.get(&c.2) {
                Some(Some((mod_id, file_id, name))) if mod_id.to_string() == item.project_id && file_id.to_string() == item.file_id => Some((c, name.clone())),
                _ => None,
            }
        });
        let found: Option<(&(String, PathBuf, u32), String)> = if let Some((c, name)) = by_api {
            Some((c, if name.is_empty() { c.0.clone() } else { name }))
        } else if let Some(c) = candidates.iter().find(|c| item.fingerprint != 0 && c.2 == item.fingerprint as u32) {
            Some((c, if item.file_name.is_empty() { c.0.clone() } else { item.file_name.clone() }))
        } else if !wanted.is_empty() {
            candidates.iter().find(|c| {
                let lower = c.0.to_lowercase();
                lower == wanted || (lower.starts_with(&format!("{stem} (")) && (lower.ends_with(").jar") || lower.ends_with(").zip")))
            }).map(|c| (c, item.file_name.clone()))
        } else { None };
        let Some((candidate, target_name)) = found else { continue; };
        if target_name.is_empty() || target_name.contains(['/', '\\']) { continue; }
        let target_dir = content_dir(&base, &item.kind);
        let _ = fs::create_dir_all(&target_dir);
        if fs::copy(&candidate.1, target_dir.join(&target_name)).is_ok() {
            updates.push((item.project_id.clone(), item.file_id.clone(), target_name));
        }
    }
    if !updates.is_empty() {
        let json_path = base.join("modhaven-blocked-mods.json");
        if let Ok(data) = fs::read(&json_path) {
            let mut items: Vec<Value> = serde_json::from_slice(&data).unwrap_or_default();
            for (project_id, file_id, file_name) in &updates {
                for entry in items.iter_mut() {
                    if text(entry, "projectId") == *project_id && text(entry, "fileId") == *file_id { entry["fileName"] = serde_json::json!(file_name); }
                }
            }
            let _ = fs::write(&json_path, serde_json::to_vec_pretty(&items).unwrap_or_default());
        }
    }
    read_blocked_mods(&app, &instance_id)
}

fn prepare_instance_blocking(app: tauri::AppHandle, id: &str) -> Result<(), String> {
    if !running_instances().lock().map_err(|e| e.to_string())?.insert(id.to_string()) {
        return Ok(());
    }
    emit_launch_state(&app, id, "starting", "Wird vorbereitet …", None);
    let result = launch_instance_inner(app.clone(), id, true);
    if let Ok(mut running) = running_instances().lock() { running.remove(id); }
    emit_launch_state(&app, id, "idle", "", None);
    result
}

#[tauri::command]
async fn prepare_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || prepare_instance_blocking(app, &instance_id)).await.map_err(|e| e.to_string())?
}

fn launch_instance_blocking(app: tauri::AppHandle, id: &str) -> Result<(), String> {
    if !running_instances().lock().map_err(|e| e.to_string())?.insert(id.to_string()) {
        return Err("Diese Instanz läuft bereits oder startet gerade.".into());
    }
    emit_launch_state(&app, id, "starting", "Starte …", None);
    let result = launch_instance_inner(app.clone(), id, false);
    if result.is_err() {
        if let Ok(mut running) = running_instances().lock() { running.remove(id); }
        emit_launch_state(&app, id, "idle", "", None);
    }
    result
}

fn launch_instance_inner(app:tauri::AppHandle,id:&str,prepare_only:bool)->Result<(),String>{
    log_info(&app, format!("=== Launch gestartet für Instanz-ID: {id} ==="));

    let base = match instance_path(&app, id) {
        Ok(p) => { log_info(&app, format!("Instanz-Pfad: {}", p.display())); p }
        Err(e) => { log_error(&app, format!("Instanz-Pfad nicht gefunden: {e}")); return Err(e); }
    };
    let data = match fs::read(base.join("modhaven-instance.json")) {
        Ok(d) => d,
        Err(e) => { let msg = e.to_string(); log_error(&app, format!("modhaven-instance.json lesen fehlgeschlagen: {msg}")); return Err(msg); }
    };
    let info: InstanceInfo = match serde_json::from_slice::<InstanceInfo>(&data) {
        Ok(i) => {
            log_info(&app, format!("Instanz geladen: name={}, version={}, loader={} {}", i.name, i.version, i.loader, i.loader_version));
            i
        }
        Err(e) => {
            let msg = e.to_string();
            log_error(&app, format!("Instanz-JSON ungültig: {msg}"));
            return Err(msg);
        }
    };

    let global_settings = read_global_launch_settings(&app)?;
    let instance_settings = LaunchSettings { pre_command: info.pre_command.clone(), post_command: info.post_command.clone(), wrapper_command: info.wrapper_command.clone(), environment_variables: info.environment_variables.clone(), hide_window_when_game_runs: false, java_args: info.java_args.clone() };
    validate_launch_settings(&global_settings)?;
    validate_launch_settings(&instance_settings)?;

    let (player_name, player_id, access_token) = if prepare_only {
        (String::new(), String::new(), String::new())
    } else {
        emit_launch_state(&app, id, "starting", "Schritt 1/5: Anmeldung bei Microsoft …", None);
        obtain_login(&app, Some(id))?
    };
    let account = Account::Microsoft { username: player_name, uuid: player_id, access_token };

    let mc_dir = base.join(".minecraft");
    fs::create_dir_all(&mc_dir).map_err(|e| e.to_string())?;
    sync_options_before_launch(&app, &mc_dir, &info.version, info.sync_options);
    apply_display_preferences(&mc_dir.join("options.txt"), &info.display_mode, info.window_width, info.window_height)?;

    log_info(&app, format!("Minecraft Vanilla-Dateien werden vorbereitet (Version {}) …", info.version));
    let shared_dir = shared_minecraft_dir(&app)?;
    fs::create_dir_all(&shared_dir).map_err(|e| e.to_string())?;
    log_info(&app, format!("Gemeinsamer Ordner für Bibliotheken/Assets/Versionen: {}", shared_dir.display()));
    adopt_into_shared_dir(&app, &mc_dir, &shared_dir);
    let _install_guard = install_lock().lock().unwrap_or_else(|e| e.into_inner());
    mc_launcher_core::net::download::set_verified_cache(shared_dir.join("verified-files.json"));
    let launcher = Launcher::new(&shared_dir);
    emit_launch_state(&app, id, "starting", "Schritt 2/5: Minecraft-Dateien werden geprüft …", None);
    let mut vanilla_reporter = launch_progress_reporter(app.clone(), id.to_string(), "Minecraft-Dateien");
    if let Err(e) = launcher.install_with_progress(InstallRequest::vanilla(&info.version), &mut vanilla_reporter) {
        let msg = format!("Minecraft-Dateien konnten nicht vorbereitet werden: {e}");
        log_error(&app, &msg);
        return Err(msg);
    }
    log_info(&app, "Vanilla-Dateien OK");

    let java_info = mc_launcher_core::runtime::get_version_runtime_information(&info.version, &shared_dir);
    let java_major = java_info.as_ref().map(|v| v.java_major_version as u32).unwrap_or_else(|| required_java(&info.version));
    log_info(&app, format!("Benötigte Java-Major-Version: {java_major}"));

    emit_launch_state(&app, id, "starting", "Schritt 3/5: Java wird gesucht …", None);
    let java = if !info.java_path.trim().is_empty() {
        log_info(&app, format!("Verwende manuell gesetzte Java-Installation: {}", info.java_path));
        let path = PathBuf::from(&info.java_path);
        let (_, found_major) = inspect_java(&path).ok_or_else(|| {
            let msg = format!("Die ausgewählte Java-Datei kann nicht gestartet werden: {}", info.java_path);
            log_error(&app, &msg);
            msg
        })?;
        if found_major < java_major {
            let msg = format!("Diese Instanz benötigt Java {java_major} oder neuer. Die ausgewählte Installation ist Java {found_major}.");
            log_error(&app, &msg);
            return Err(msg);
        }
        path
    } else {
        match find_compatible_java(java_major, java_folder_path(&app)) {
            Ok(path) => {
                log_info(&app, format!("System-Java gefunden: {}", path.display()));
                path
            }
            Err(_) => {
                log_info(&app, "Kein passendes System-Java gefunden – versuche Mojang-Runtime herunterzuladen …");
                let runtime_name = match java_info.as_ref().map(|v| v.name.clone()) {
                    Some(name) => {
                        log_info(&app, format!("Runtime-Name aus Version-JSON: {name}"));
                        name
                    }
                    None => {
                        log_info(&app, format!("Keine Runtime in Version-JSON – suche Fallback für Java {java_major} …"));
                        match resolve_mojang_runtime_name(java_major) {
                            Ok(name) => {
                                log_info(&app, format!("Fallback-Runtime gewählt: {name}"));
                                name
                            }
                            Err(msg) => {
                                log_error(&app, &msg);
                                return Err(msg);
                            }
                        }
                    }
                };
                log_info(&app, format!("Mojang-Runtime-Name: {runtime_name}"));
                // Java liegt im selben Ordner wie "instances" und "shared":
                // <Speicherort>/runtime/<java-name>-<plattform>/bin/... (z. B. java-runtime-delta-windows-x64)
                let runtime_root = shared_dir.parent().map(Path::to_path_buf).unwrap_or_else(|| shared_dir.clone());
                log_info(&app, format!("Runtime-Zielordner: {}", runtime_root.display()));
                let path = mc_launcher_core::runtime::get_executable_path(&runtime_name, &runtime_root);
                if path.as_ref().is_none_or(|p| !p.is_file()) {
                    emit_launch_state(&app, id, "starting", "Schritt 3/5: Java wird heruntergeladen (kann einige Minuten dauern) …", None);
                    log_info(&app, "Runtime fehlt – Download startet jetzt (kann einige Minuten dauern) …");
                    if let Err(e) = mc_launcher_core::runtime::install_jvm_runtime(&runtime_name, &runtime_root, &mc_launcher_core::types::CallbackDict::default()) {
                        let msg = format!("Java {java_major} wird benötigt. Die passende Java-Laufzeit konnte nicht heruntergeladen werden: {e}");
                        log_error(&app, &msg);
                        return Err(msg);
                    }
                    log_info(&app, "Runtime-Download abgeschlossen");
                } else {
                    match mc_launcher_core::runtime::is_runtime_outdated(&runtime_name, &runtime_root) {
                        Some(true) => {
                            emit_launch_state(&app, id, "starting", "Schritt 3/5: Java wird aktualisiert …", None);
                            log_info(&app, "Es gibt eine neuere Java-Laufzeit von Mojang – Update startet jetzt …");
                            match mc_launcher_core::runtime::install_jvm_runtime(&runtime_name, &runtime_root, &mc_launcher_core::types::CallbackDict::default()) {
                                Ok(()) => log_info(&app, "Java-Update abgeschlossen"),
                                Err(e) => log_info(&app, format!("Java-Update fehlgeschlagen, die vorhandene Laufzeit wird weiter verwendet: {e}")),
                            }
                        }
                        Some(false) => log_info(&app, "Runtime war bereits vorhanden und ist aktuell"),
                        None => log_info(&app, "Runtime war bereits vorhanden (Aktualisierungsprüfung nicht möglich)"),
                    }
                }
                mc_launcher_core::runtime::get_executable_path(&runtime_name, &runtime_root).ok_or_else(|| {
                    let msg = format!("Die verwaltete Java-{java_major}-Laufzeit wurde installiert, aber ihre Startdatei fehlt.");
                    log_error(&app, &msg);
                    msg
                })?
            }
        }
    };
    log_info(&app, format!("Java-Executable: {}", java.display()));

    let loader = match info.loader.to_ascii_lowercase().as_str() {
        "fabric" => Some(LoaderSpec::Fabric { version: if info.loader_version.is_empty() { LoaderVersion::LatestStable } else { LoaderVersion::Exact(info.loader_version.clone()) } }),
        "quilt" => Some(LoaderSpec::Quilt { version: if info.loader_version.is_empty() { LoaderVersion::LatestStable } else { LoaderVersion::Exact(info.loader_version.clone()) } }),
        "forge" => Some(LoaderSpec::Forge { version: if info.loader_version.is_empty() { LoaderVersion::Latest } else { LoaderVersion::Exact(normalize_forge_version(&info.version, &info.loader_version)) } }),
        "neoforge" => Some(LoaderSpec::NeoForge { version: if info.loader_version.is_empty() { LoaderVersion::Latest } else { LoaderVersion::Exact(info.loader_version.clone()) } }),
        _ => None,
    };
    log_info(&app, format!("Loader: {:?} / Version: {}", info.loader, info.loader_version));

    emit_launch_state(&app, id, "starting", "Schritt 4/5: Modloader und Bibliotheken werden installiert …", None);
    log_info(&app, "Modloader + restliche Dateien werden installiert …");
    let mut loader_reporter = launch_progress_reporter(app.clone(), id.to_string(), "Spieldateien");
    let install = match launcher.install_with_progress(InstallRequest {
        minecraft_version: info.version.clone(),
        loader,
        java_executable: Some(java.clone()),
        java: mc_launcher_core::install::JavaInstallPolicy::Auto,
    }, &mut loader_reporter) {
        Ok(i) => { log_info(&app, format!("Install OK – version_id: {}", i.version_id)); i }
        Err(e) => {
            let msg = format!("Minecraft konnte nicht vorbereitet werden: {e}");
            log_error(&app, &msg);
            return Err(msg);
        }
    };

    if prepare_only {
        log_info(&app, "Vorbereitung abgeschlossen (kein Start).");
        return Ok(());
    }
    let version = match launcher.load_version(&install.version_id) {
        Ok(v) => v,
        Err(e) => {
            let msg = e.to_string();
            log_error(&app, format!("Version laden fehlgeschlagen: {msg}"));
            return Err(msg);
        }
    };
    emit_launch_state(&app, id, "starting", "Schritt 5/5: Minecraft wird gestartet …", None);
    log_info(&app, "Version geladen – Launch-Befehl wird gebaut …");
    let mut command = match launcher.build_launch_command_from_version(&version, LaunchOptions {
        account,
        java_executable: Some(java),
        game_directory: Some(mc_dir),
        launcher_name: "Modhaven".into(),
        launcher_version: "0.3".into(),
        ..Default::default()
    }) {
        Ok(c) => c,
        Err(e) => {
            let msg = e.to_string();
            log_error(&app, format!("Launch-Befehl bauen fehlgeschlagen: {msg}"));
            return Err(msg);
        }
    };
    command.args.retain(|arg| !arg.starts_with("-Xms") && !arg.starts_with("-Xmx"));
    let max_memory_mb = {
        info.max_memory_mb.max(1024)
    };
    log_info(&app, format!("Speicher: -Xms{}M -Xmx{}M", info.min_memory_mb.min(max_memory_mb), max_memory_mb));
    command.args.insert(0, format!("-Xmx{}M", max_memory_mb));
    command.args.insert(0, format!("-Xms{}M", info.min_memory_mb.min(max_memory_mb)));
    // Eigene Java-Argumente (global, dann Instanz) direkt hinter den Speicherangaben einfügen.
    let mut extra_java_args = split_arguments(&global_settings.java_args);
    extra_java_args.extend(split_arguments(&info.java_args));
    extra_java_args.retain(|arg| !arg.starts_with("-Xms") && !arg.starts_with("-Xmx"));
    if !extra_java_args.is_empty() { log_info(&app, format!("Zusätzliche Java-Argumente: {}", extra_java_args.join(" "))); }
    for (offset, arg) in extra_java_args.into_iter().enumerate() { command.args.insert(2 + offset, arg); }
    let mut launch_environment = command.env.into_iter().collect::<BTreeMap<_,_>>();
    launch_environment.extend(global_settings.environment_variables.clone());
    launch_environment.extend(instance_settings.environment_variables.clone());
    launch_environment.insert("MODHAVEN_INSTANCE_ID".into(), info.id.clone());
    launch_environment.insert("MODHAVEN_INSTANCE_NAME".into(), info.name.clone());
    launch_environment.insert("MODHAVEN_INSTANCE_PATH".into(), info.path.clone());
    launch_environment.insert("MODHAVEN_GAME_VERSION".into(), info.version.clone());
    launch_environment.insert("MODHAVEN_MODLOADER".into(), info.loader.clone());
    let mut pre_hooks = Vec::new();
    if !global_settings.pre_command.trim().is_empty() { pre_hooks.push(("Globaler Vor-Befehl", global_settings.pre_command.as_str())); }
    if !instance_settings.pre_command.trim().is_empty() { pre_hooks.push(("Instanz-Vor-Befehl", instance_settings.pre_command.as_str())); }
    for (label, script) in pre_hooks {
        log_info(&app, format!("Führe {label} aus …"));
        if let Err(e) = run_shell_hook(script, label, &command.working_dir, &launch_environment, None) {
            log_error(&app, format!("{label} fehlgeschlagen: {e}"));
            return Err(e);
        }
    }

    // Java öffnet JARs nicht, wenn Pfade das Windows-Präfix \\?\ tragen.
    let had_extended = command.working_dir.to_string_lossy().contains(r"\\?\")
        || command.executable.to_string_lossy().contains(r"\\?\")
        || command.args.iter().any(|arg| arg.contains(r"\\?\"));
    if had_extended {
        log_info(&app, "Entferne Windows-Pfadpräfix \\\\?\\ aus Java-Argumenten (sonst ClassNotFoundException)");
        command.executable = strip_windows_extended_path(&command.executable);
        command.working_dir = strip_windows_extended_path(&command.working_dir);
        for arg in &mut command.args {
            if arg.contains(r"\\?\") {
                *arg = strip_windows_extended_prefix(arg);
            }
        }
    }

    let wrapper = if instance_settings.wrapper_command.trim().is_empty() { &global_settings.wrapper_command } else { &instance_settings.wrapper_command };
    let wrapper_parts = parse_wrapper_command(wrapper)?;
    let mut process = if let Some((program, args)) = wrapper_parts.split_first() {
        log_info(&app, format!("Wrapper aktiv: {program} {:?}", args));
        let mut wrapped = Command::new(program);
        wrapped.args(args).arg(&command.executable).args(&command.args);
        wrapped
    } else {
        log_info(&app, format!("Starte direkt: {}", command.executable.display()));
        let mut direct = Command::new(&command.executable);
        direct.args(&command.args);
        direct
    };
    process
        .current_dir(&command.working_dir)
        .envs(&launch_environment)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        process.creation_flags(0x08000000);
    }
    // Ausführlichen Startbefehl loggen (hilft bei schnellen Crashes)
    log_info(&app, format!("Executable: {}", command.executable.display()));
    log_info(&app, format!("Arbeitsverzeichnis: {}", command.working_dir.display()));
    log_info(&app, format!("Java-Args (Auszug): {}", command.args.iter().take(12).cloned().collect::<Vec<_>>().join(" ")));

    let mut child = match process.spawn() {
        Ok(c) => {
            log_info(&app, "Minecraft-Prozess erfolgreich gestartet – warte auf Ausgabe …");
            emit_launch_state(&app, id, "running", "Läuft", None);
            if let Ok(mut pids) = instance_pids().lock() { pids.insert(id.to_string(), c.id()); }
            discord_game_started(&app, id, &info.name, &info.version, &info.loader);
            c
        }
        Err(e) => {
            let msg = format!("Minecraft konnte nicht gestartet werden: {e}");
            log_error(&app, &msg);
            return Err(msg);
        }
    };

    let hide_window = global_settings.hide_window_when_game_runs;
    if hide_window { if let Some(window)=app.get_webview_window("main") { let _=window.hide(); } }
    let started_at = Instant::now();
    let manifest_path = base.join("modhaven-instance.json");
    let app_for_monitor = app.clone();
    let mut post_hooks = Vec::new();
    if !instance_settings.post_command.trim().is_empty() { post_hooks.push(("Instanz-Nach-Befehl".to_string(), instance_settings.post_command)); }
    if !global_settings.post_command.trim().is_empty() { post_hooks.push(("Globaler Nach-Befehl".to_string(), global_settings.post_command)); }
    let working_dir = command.working_dir;
    let instance_id = id.to_string();
    let hook_log_path = base.join("modhaven-hook-errors.log");
    let sync_mc_dir = base.join(".minecraft");
    let sync_version = info.version.clone();
    let sync_enabled = info.sync_options;
    std::thread::spawn(move || {
        let exit_code = child.wait().ok().and_then(|status| status.code()).unwrap_or(-1);
        let elapsed = started_at.elapsed().as_secs();
        let killed_by_user = instance_pids().lock().map(|mut pids| pids.remove(&instance_id).is_none()).unwrap_or(false);
        if killed_by_user {
            log_info(&app_for_monitor, format!("Minecraft wurde von dir beendet (Laufzeit {elapsed}s)"));
        } else if exit_code == 0 {
            log_info(&app_for_monitor, format!("Minecraft beendet (Exit-Code 0, Laufzeit {elapsed}s)"));
        } else {
            log_error(&app_for_monitor, format!("Minecraft beendet mit Exit-Code {exit_code} (Laufzeit {elapsed}s) – Details in .minecraft/logs/latest.log der Instanz"));
        }
        if let Ok(mut running) = running_instances().lock() { running.remove(&instance_id); }
        sync_options_after_exit(&app_for_monitor, &sync_mc_dir, &sync_version, sync_enabled);
        discord_game_stopped(&app_for_monitor, &instance_id);
        if exit_code == 0 || killed_by_user {
            emit_launch_state(&app_for_monitor, &instance_id, "stopped", "", None);
        } else {
            emit_launch_state(&app_for_monitor, &instance_id, "crashed", &format!("Minecraft wurde mit einem Fehler beendet (Exit-Code {exit_code}). Details stehen auf der Log-Seite."), None);
        }
        for (label, script) in post_hooks {
            if let Err(error) = run_shell_hook(&script, &label, &working_dir, &launch_environment, Some(exit_code)) {
                if let Ok(mut log) = fs::OpenOptions::new().create(true).append(true).open(&hook_log_path) {
                    let _ = writeln!(log, "[{label}] {error}");
                }
            }
        }
        if let Ok(bytes)=fs::read(&manifest_path) {
            if let Ok(mut info)=serde_json::from_slice::<InstanceInfo>(&bytes) {
                info.play_time_seconds=info.play_time_seconds.saturating_add(elapsed);
                if let Ok(data)=serde_json::to_vec_pretty(&info) { let _=fs::write(&manifest_path,data); let _=app_for_monitor.emit("instance-playtime-updated",serde_json::json!({"instanceId":info.id,"playTimeSeconds":info.play_time_seconds})); }
            }
        }
        if hide_window { if let Some(window)=app_for_monitor.get_webview_window("main") { let _=window.show(); let _=window.set_focus(); } }
    });
    Ok(())
}

fn apply_display_preferences(options_path: &Path, mode: &str, width: u32, height: u32) -> Result<(), String> {
    if mode == "default" { return Ok(()); }
    if !matches!(mode, "fullscreen" | "windowed") { return Err("Unbekannter Anzeigemodus für Minecraft.".into()); }
    if !(640..=7680).contains(&width) || !(480..=4320).contains(&height) { return Err("Die Fenstergröße muss mindestens 640 × 480 und höchstens 7680 × 4320 Pixel betragen.".into()); }
    let current=fs::read_to_string(options_path).unwrap_or_default();
    let mut options=BTreeMap::<String,String>::new();
    for line in current.lines() { if let Some((key,value))=line.split_once(':') { options.insert(key.to_string(),value.to_string()); } }
    options.insert("fullscreen".into(),(mode=="fullscreen").to_string());
    options.insert("overrideWidth".into(),if mode=="windowed" { width.to_string() } else { "0".into() });
    options.insert("overrideHeight".into(),if mode=="windowed" { height.to_string() } else { "0".into() });
    let data=options.into_iter().map(|(key,value)|format!("{key}:{value}")).collect::<Vec<_>>().join("\n")+"\n";
    fs::write(options_path,data).map_err(|e|format!("Minecraft-Anzeigeeinstellungen konnten nicht gespeichert werden: {e}"))
}

fn parse_wrapper_command(input: &str) -> Result<Vec<String>, String> {
    let mut parts = Vec::new();
    let mut current = String::new();
    let mut quote = None;
    let mut escaped = false;
    let mut started = false;
    let mut chars = input.trim().chars().peekable();
    while let Some(ch) = chars.next() {
        if escaped { current.push(ch); escaped = false; started = true; continue; }
        if ch == '\\' && chars.peek().is_some_and(|next| matches!(next, '\\' | '"' | '\'' | ' ' | '\t')) { escaped = true; continue; }
        if let Some(active_quote) = quote {
            if ch == active_quote { quote = None; } else { current.push(ch); }
            started = true;
            continue;
        }
        if ch == '"' || ch == '\'' { quote = Some(ch); started = true; continue; }
        if ch.is_whitespace() {
            if started { parts.push(std::mem::take(&mut current)); started = false; }
        } else { current.push(ch); started = true; }
    }
    if escaped { current.push('\\'); }
    if quote.is_some() { return Err("Im Wrapper-Befehl fehlt ein schließendes Anführungszeichen.".into()); }
    if started { parts.push(current); }
    Ok(parts)
}

fn run_shell_hook(script: &str, label: &str, working_dir: &Path, environment: &BTreeMap<String, String>, exit_code: Option<i32>) -> Result<(), String> {
    if script.trim().is_empty() { return Ok(()); }
    let mut scoped_environment = environment.clone();
    if let Some(code) = exit_code { scoped_environment.insert("MODHAVEN_EXIT_CODE".into(), code.to_string()); }
    let mut shell = if cfg!(windows) {
        let mut command = Command::new("cmd.exe");
        command.args(["/D", "/S", "/C", script]);
        command
    } else {
        let mut command = Command::new("sh");
        command.args(["-c", script]);
        command
    };
    shell.current_dir(working_dir).envs(&scoped_environment);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        shell.creation_flags(0x08000000);
    }
    let status: ExitStatus = shell.status().map_err(|e| format!("{label} konnte nicht gestartet werden: {e}"))?;
    if !status.success() { return Err(format!("{label} wurde mit Status {} beendet.", status.code().map(|code| code.to_string()).unwrap_or_else(|| "unbekannt".into()))); }
    Ok(())
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

fn curseforge_download_error(status: reqwest::StatusCode, item: &str) -> String {
    match status.as_u16() {
        403 => format!("CurseForge verweigert den Download von {item} (403). Prüfe deinen API-Key; möglicherweise ist dieser Inhalt für Drittanbieter-Launcher gesperrt. Modhaven umgeht solche Sperren nicht."),
        404 => format!("Die CurseForge-Datei für {item} ist nicht verfügbar (404). Sie wurde möglicherweise entfernt oder ist nicht mehr herunterladbar."),
        code => format!("CurseForge-Download für {item} fehlgeschlagen (HTTP {code})."),
    }
}

fn check_curseforge_file_available(file: &Value, item: &str) -> Result<(), String> {
    if file.get("isAvailable").and_then(Value::as_bool) == Some(false) {
        return Err(format!("CurseForge markiert {item} als nicht verfügbar. Modhaven lädt die Datei nicht über Umwege herunter."));
    }
    Ok(())
}

fn parse_author_memory_mb(description: &str) -> Option<u32> {
    let lower = description.to_lowercase();
    let labels = ["recommended memory allocation", "recommended memory", "recommended ram", "memory recommendation", "ram recommendation", "recommended:"];
    for label in labels {
        let Some(at) = lower.find(label) else { continue; };
        let tail = lower[at + label.len()..].chars().take(100).collect::<String>();
        let Some(start) = tail.find(|c: char| c.is_ascii_digit()) else { continue; };
        let number_end = tail[start..].find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).map(|i| start + i).unwrap_or(tail.len());
        let Ok(value) = tail[start..number_end].replace(',', ".").parse::<f64>() else { continue; };
        let unit = tail[number_end..].trim_start();
        let mb = if unit.starts_with("gb") || unit.starts_with('g') { value * 1024.0 }
            else if unit.starts_with("mb") || unit.starts_with('m') { value }
            else { continue; };
        let result = mb.round() as u32;
        if (512..=65536).contains(&result) { return Some(result); }
    }
    None
}

fn curseforge_manifest_memory_mb(manifest: &Value) -> Option<u32> {
    let mb = manifest.get("minecraft")?.get("recommendedRam")?.as_u64()?;
    (512..=65536).contains(&mb).then_some(mb as u32)
}

async fn get_author_memory_recommendation(client: &reqwest::Client, pack: &Pack, key: &str) -> Option<u32> {
    if let Some(value) = parse_author_memory_mb(&pack.description) { return Some(value); }
    let body = if pack.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}", pack.id)).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        text(&data, "body")
    } else if pack.source == "CurseForge" && !key.trim().is_empty() {
        let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/description", pack.id)).header("x-api-key", key).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        data.get("data").and_then(Value::as_str).unwrap_or_default().to_string()
    } else { String::new() };
    parse_author_memory_mb(&body)
}

#[tauri::command]
async fn get_pack_memory_recommendation(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<u32>, String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Some(value) = info.author_memory_mb { return Ok(Some(value)); }
    if !["CurseForge", "Modrinth"].contains(&info.source.as_str()) || info.project_id.is_empty() { return Ok(None); }
    let pack = Pack { source:info.source.clone(), id:info.project_id.clone(), slug:String::new(), title:info.name.clone(), description:String::new(), icon:String::new(), url:String::new(), downloads:0, version:info.version.clone(), loader:info.loader.clone(), score:0 };
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (memory recommendation)").build().map_err(|e| e.to_string())?;
    let recommendation = get_author_memory_recommendation(&client, &pack, &curseforge_key).await;
    if let Some(value) = recommendation {
        info.author_memory_mb = Some(value);
        apply_author_memory(&mut info, value);
        fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(recommendation)
}

/// Tage seit 1970 aus einem Datum wie "2025-03-14T12:00:00Z".
fn iso_days(value: &str) -> Option<i64> {
    let year: i64 = value.get(0..4)?.parse().ok()?;
    let month: i64 = value.get(5..7)?.parse().ok()?;
    let day: i64 = value.get(8..10)?.parse().ok()?;
    let year = if month <= 2 { year - 1 } else { year };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

fn today_days() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_secs() / 86_400) as i64).unwrap_or(0)
}

/// "Aktuell beliebt": durchschnittliche Downloads pro Tag seit der Veröffentlichung.
/// Alte Giganten verlieren dadurch gegenüber Packs, die gerade stark wachsen.
fn trend_score(hit: &Value) -> u64 {
    let age = iso_days(&text(hit, "date_created")).map(|d| (today_days() - d).max(0)).unwrap_or(365) as u64;
    number(hit, "downloads").saturating_mul(100) / (age + 30)
}

fn updated_within(hit: &Value, days: i64) -> bool {
    iso_days(&text(hit, "date_modified")).map(|d| today_days() - d <= days).unwrap_or(false)
}

async fn search_modrinth(query: &str, version: &str, loader: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (modpack launcher)"))
        .build()
        .map_err(|e| e.to_string())?;
    let mut facets = vec![vec![format!("project_type:{project_type}")]];
    if !version.is_empty() { facets.push(vec![format!("versions:{version}")]); }
    if !loader.is_empty() && project_type == "mod" { facets.push(vec![format!("categories:{loader}")]); }
    let facets = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    // Ohne Suchbegriff und bei Modpacks: "aktuell beliebt" statt "alle Zeit".
    // Modrinth hat keinen Trend-Index, deshalb werden mehrere Listen gemischt und selbst bewertet.
    let trending = query.is_empty() && project_type == "modpack";
    let indexes: Vec<(&str, &str)> = if trending {
        vec![("downloads", "100"), ("follows", "100"), ("newest", "100")]
    } else {
        vec![(if query.is_empty() { "downloads" } else { "relevance" }, "40")]
    };
    let fetches = indexes.iter().map(|(index, limit)| {
        let mut request = client.get("https://api.modrinth.com/v2/search")
            .query(&[("limit", *limit), ("index", *index), ("facets", facets.as_str())]);
        if !query.is_empty() { request = request.query(&[("query", query)]); }
        async move {
            let response: Value = request.send().await.map_err(|e| format!("Modrinth: {e}"))?
                .error_for_status().map_err(|e| format!("Modrinth: {e}"))?
                .json().await.map_err(|e| format!("Modrinth: {e}"))?;
            Ok::<Vec<Value>, String>(response.get("hits").and_then(Value::as_array).cloned().unwrap_or_default())
        }
    });
    let mut hits: Vec<Value> = Vec::new();
    let mut first_error: Option<String> = None;
    let mut seen_ids: HashSet<String> = HashSet::new();
    for result in futures_util::future::join_all(fetches).await {
        match result {
            Ok(list) => for hit in list { if seen_ids.insert(text(&hit, "project_id")) { hits.push(hit); } },
            Err(error) => { if first_error.is_none() { first_error = Some(error); } }
        }
    }
    if hits.is_empty() { if let Some(error) = first_error { return Err(error); } }
    if trending {
        // Nur Packs, die in den letzten 120 Tagen aktualisiert wurden (sonst alle, falls zu wenige übrig bleiben)
        let fresh: Vec<Value> = hits.iter().filter(|hit| updated_within(hit, 120)).cloned().collect();
        if fresh.len() >= 10 { hits = fresh; }
        hits.sort_by_key(|hit| std::cmp::Reverse(trend_score(hit)));
        hits.truncate(40);
    }
    let packs: Vec<Pack> = hits.iter().map(|hit| {
        Pack {
            source: "Modrinth".into(),
            id: text(hit, "project_id"),
            slug: text(hit, "slug"),
            title: text(hit, "title"),
            description: text(hit, "description"),
            icon: text(hit, "icon_url"),
            url: format!("https://modrinth.com/{}/{}", project_type, text(hit, "slug")),
            downloads: number(hit, "downloads"),
            version: hit.get("versions").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).unwrap_or_default().to_string(),
            loader: String::new(),
            score: if trending { trend_score(hit) } else { number(hit, "follows") },
        }
    }).collect();

    // Modrinth's search result contains game versions, but loader names live on project versions.
    // Fill the visible pack metadata from the latest version records in a small concurrent batch.
    let details = stream::iter(packs.into_iter().map(|mut pack| {
        let client = client.clone();
        let requested_version = version.to_string();
        async move {
            let endpoint = format!("https://api.modrinth.com/v2/project/{}/version", pack.id);
            if let Ok(response) = client.get(endpoint).send().await {
                if response.status().is_success() {
                    if let Ok(versions) = response.json::<Value>().await {
                        if let Some(records) = versions.as_array() {
                            let selected = records.iter().find(|record| {
                                record.get("game_versions").and_then(Value::as_array).map(|items| items.iter().any(|v| v.as_str() == Some(requested_version.as_str()))).unwrap_or(false)
                            }).or_else(|| records.first());
                            if let Some(record) = selected {
                                if let Some(loaders) = record.get("loaders").and_then(Value::as_array) {
                                    pack.loader = loaders.iter().filter_map(Value::as_str).map(|loader| match loader {
                                        "neoforge" => "NeoForge", "forge" => "Forge", "fabric" => "Fabric", "quilt" => "Quilt", other => other,
                                    }).collect::<Vec<_>>().join(" · ");
                                }
                                if let Some(versions) = record.get("game_versions").and_then(Value::as_array) {
                                    let chosen = versions.iter().filter_map(Value::as_str).find(|v| !requested_version.is_empty() && *v == requested_version).or_else(|| versions.first().and_then(Value::as_str));
                                    if let Some(chosen) = chosen { pack.version = chosen.to_string(); }
                                }
                            }
                        }
                    }
                }
            }
            pack
        }
    })).buffer_unordered(6).collect::<Vec<_>>().await;
    let mut details = details;
    if trending { details.sort_by(|a, b| b.score.cmp(&a.score)); }
    Ok(details)
}

async fn search_curseforge(query: &str, version: &str, loader: &str, key: &str, class_id: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    if key.trim().is_empty() { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let mut request = client.get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", key)
        .query(&[("gameId", "432"), ("classId", class_id), ("pageSize", "40"), ("sortField", "2"), ("sortOrder", "desc")]);
    if !query.is_empty() { request = request.query(&[("searchFilter", query)]); }
    if !version.is_empty() { request = request.query(&[("gameVersion", version)]); }
    let loader_id = match loader { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
    if let Some(id) = loader_id { request = request.query(&[("modLoaderType", id)]); }
    let response: Value = request.send().await.map_err(|e| format!("CurseForge: {e}"))?
        .error_for_status().map_err(|e| format!("CurseForge: {e}"))?
        .json().await.map_err(|e| format!("CurseForge: {e}"))?;
    let packs = response.get("data").and_then(Value::as_array).into_iter().flatten().map(|hit| {
        let logo = hit.get("logo").unwrap_or(&Value::Null);
        let latest_index = hit.get("latestFilesIndexes").and_then(Value::as_array).and_then(|a| a.first()).unwrap_or(&Value::Null);
        let version_name = text(latest_index, "gameVersion");
        let loader_name = match latest_index.get("modLoader").and_then(Value::as_u64).unwrap_or_default() {
            1 => "Forge", 4 => "Fabric", 5 => "Quilt", 6 => "NeoForge", _ => "",
        }.to_string();
        Pack {
            source: "CurseForge".into(),
            id: hit.get("id").map(Value::to_string).unwrap_or_default(),
            slug: text(hit, "slug"),
            title: text(hit, "name"),
            description: text(hit, "summary"),
            icon: text(logo, "url"),
            url: format!("https://www.curseforge.com/minecraft/{}/{}", project_type, text(hit, "slug")),
            downloads: number(hit, "downloadCount"),
            version: version_name,
            loader: loader_name,
            score: number(hit, "downloadCount"),
        }
    }).collect();
    Ok(packs)
}

fn title_rank(title: &str, query: &str) -> Option<i32> {
    let title = title.to_lowercase();
    let query = query.to_lowercase();
    if query.is_empty() { return Some(0); }
    if title == query { return Some(10_000); }
    if title.starts_with(&query) { return Some(8_000); }
    if title.contains(&query) { return Some(6_500); }
    let words: Vec<&str> = query.split_whitespace().filter(|w| w.chars().count() > 1).collect();
    if words.is_empty() { return None; }
    let matches = words.iter().filter(|word| title.contains(**word)).count();
    if matches * 5 < words.len() * 3 { return None; }
    Some(matches as i32 * 100 - (title.len() as i32 - query.len() as i32).abs())
}

#[tauri::command]
async fn search_packs(query: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, "modpack"),
        search_curseforge(&query, &version, &loader, &curseforge_key, "4471", "modpacks")
    );
    let mut packs = Vec::new();
    if let Ok(items) = modrinth { packs.extend(items); }
    if let Ok(items) = curseforge { packs.extend(items); }
    if packs.is_empty() && !query.is_empty() { return Err("Die Suche lieferte keine Ergebnisse. Prüfe Verbindung und CurseForge-Key.".into()); }
    packs.retain(|p| title_rank(&p.title, &query).is_some());
    if query.is_empty() {
        // Ohne Suchbegriff: aktuell beliebte Packs. Modrinth ist nach Trend sortiert, CurseForge nach seiner
        // eigenen Beliebtheit (sortField 2); beide Listen werden abwechselnd gemischt.
        let (modrinth_packs, curseforge_packs): (Vec<Pack>, Vec<Pack>) = packs.into_iter().partition(|p| p.source == "Modrinth");
        let mut merged = Vec::with_capacity(modrinth_packs.len() + curseforge_packs.len());
        let (mut from_modrinth, mut from_curseforge) = (modrinth_packs.into_iter(), curseforge_packs.into_iter());
        loop {
            let (a, b) = (from_modrinth.next(), from_curseforge.next());
            if a.is_none() && b.is_none() { break; }
            merged.extend(a);
            merged.extend(b);
        }
        return Ok(merged);
    }
    packs.sort_by(|a, b| {
        let ar = title_rank(&a.title, &query).unwrap_or_default();
        let br = title_rank(&b.title, &query).unwrap_or_default();
        br.cmp(&ar).then_with(|| b.downloads.cmp(&a.downloads))
    });
    Ok(packs)
}

#[tauri::command]
async fn search_mods(query: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, "mod"),
        search_curseforge(&query, &version, &loader, &curseforge_key, "6", "mc-mods")
    );
    let mut mods = Vec::new();
    if let Ok(items) = modrinth { mods.extend(items); }
    if let Ok(items) = curseforge { mods.extend(items); }
    mods.retain(|item| title_rank(&item.title, &query).is_some());
    mods.sort_by(|a, b| title_rank(&b.title, &query).unwrap_or_default().cmp(&title_rank(&a.title, &query).unwrap_or_default()).then_with(|| b.downloads.cmp(&a.downloads)));
    if mods.is_empty() && !query.is_empty() { return Err("Keine passenden Mods gefunden. Prüfe Verbindung und CurseForge-Key.".into()); }
    Ok(mods)
}

#[tauri::command]
async fn search_assets(query: String, version: String, asset_type: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (project_type, class_id, route) = match asset_type.as_str() {
        "resourcepack" => ("resourcepack", "12", "texture-packs"),
        "shader" => ("shader", "6552", "shaders"),
        _ => return Err("Unbekannter Inhaltstyp.".into()),
    };
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, "", project_type),
        search_curseforge(&query, &version, "", &curseforge_key, class_id, route)
    );
    let mut results = Vec::new();
    if let Ok(items) = modrinth { results.extend(items); }
    if let Ok(items) = curseforge { results.extend(items); }
    results.retain(|item| title_rank(&item.title, &query).is_some());
    results.sort_by(|a, b| title_rank(&b.title, &query).unwrap_or_default().cmp(&title_rank(&a.title, &query).unwrap_or_default()).then_with(|| b.downloads.cmp(&a.downloads)));
    if results.is_empty() && !query.is_empty() { return Err("Keine passenden Einträge gefunden. Prüfe Verbindung und CurseForge-Key.".into()); }
    Ok(results)
}

fn safe_component(value: &str) -> String {
    let mut result = value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect::<String>();
    while result.contains("--") { result = result.replace("--", "-"); }
    result.trim_matches('-').to_string()
}

fn instances_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let default_data = data_dir(&app)?;
    let root = settings_text(app, "storageRoot").map(PathBuf::from).unwrap_or(default_data);
    let path = root.join("instances");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn instance_path(app:&tauri::AppHandle,id:&str)->Result<PathBuf,String>{
    let root=instances_root(app)?;
    for entry in fs::read_dir(&root).map_err(|e|e.to_string())?.flatten(){
        let path=entry.path();
        if let Ok(bytes)=fs::read(path.join("modhaven-instance.json")){
            if let Ok(info)=serde_json::from_slice::<InstanceInfo>(&bytes){if info.id==id{return Ok(path);}}
        }
    }
    Err("Die Instanz wurde nicht gefunden.".into())
}

fn validate_folder_name(name:&str)->Result<(),String>{
    if name.trim().is_empty()||name=="."||name==".."||name.ends_with(' ')||name.ends_with('.')||name.chars().any(|c|c.is_control()||matches!(c,'<'|'>'|':'|'"'|'/'|'\\'|'|'|'?'|'*')){
        return Err("Der Name enthält Zeichen, die in einem Ordnernamen nicht erlaubt sind.".into());
    }
    let stem=name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){
        return Err("Dieser Name ist für einen Ordner reserviert.".into());
    }
    Ok(())
}

#[tauri::command]
fn get_storage_location(app: tauri::AppHandle) -> Result<String, String> {
    let root = match settings_text(&app, "storageRoot") { Some(root) => root, None => data_dir(&app)?.to_string_lossy().to_string() };
    Ok(root.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with("UNC\\")).map(str::to_string).unwrap_or(root))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StorageCandidate { path: String, instance_count: usize }

fn load_storage_instances(directory: &Path) -> Vec<InstanceInfo> {
    let Ok(entries) = fs::read_dir(directory) else { return Vec::new(); };
    entries.flatten().filter_map(|entry| {
        let manifest = entry.path().join("modhaven-instance.json");
        let mut info: InstanceInfo = serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
        info.path = entry.path().to_string_lossy().to_string();
        if !info.java_path.is_empty() && inspect_java(Path::new(&info.java_path)).is_none_or(|(_, major)| major < required_java(&info.version)) { info.java_path.clear(); }
        Some(info)
    }).collect()
}

fn scan_storage_tree(path: &Path, depth: usize, visited: &mut usize, found: &mut Vec<StorageCandidate>) {
    if depth > 5 || *visited >= 30000 { return; }
    *visited += 1;
    if path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("instances")) {
        let instances = load_storage_instances(path);
        if !instances.is_empty() {
            found.push(StorageCandidate { path: path.parent().unwrap_or(path).to_string_lossy().to_string(), instance_count: instances.len() });
            return;
        }
    }
    let instance_dir = path.join("instances");
    let instances = load_storage_instances(&instance_dir);
    if !instances.is_empty() {
        found.push(StorageCandidate { path: path.to_string_lossy().to_string(), instance_count: instances.len() });
        return;
    }
    let Ok(entries) = fs::read_dir(path) else { return; };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue; };
        if !kind.is_dir() || kind.is_symlink() { continue; }
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if matches!(name.as_str(), "windows" | "program files" | "program files (x86)" | "$recycle.bin" | "system volume information" | "appdata" | "local settings" | "proc" | "sys" | "dev" | "node_modules" | ".git" | "target" | "cache" | "caches") { continue; }
        scan_storage_tree(&entry.path(), depth + 1, visited, found);
        if *visited >= 30000 { break; }
    }
}

#[tauri::command]
fn scan_storage_folders(search_path: String) -> Result<Vec<StorageCandidate>, String> {
    let path = PathBuf::from(search_path.trim());
    if !path.is_dir() { return Err("Bitte wähle einen vorhandenen Ordner oder ein eingehängtes Laufwerk.".into()); }
    let mut found = Vec::new(); let mut visited = 0;
    scan_storage_tree(&path, 0, &mut visited, &mut found);
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

#[tauri::command]
fn set_storage_location(app: tauri::AppHandle, location: String) -> Result<Vec<InstanceInfo>, String> {
    let default_data = data_dir(&app)?;
    let current_root = settings_text(&app, "storageRoot").map(PathBuf::from).unwrap_or(default_data);
    let target_root = PathBuf::from(location.trim());
    if location.trim().is_empty() { return Err("Bitte gib einen Zielordner an.".into()); }
    fs::create_dir_all(&target_root).map_err(|e| format!("Zielordner kann nicht angelegt werden: {e}"))?;
    let target_root = fs::canonicalize(&target_root).map_err(|e| e.to_string())?;
    let current_root = fs::canonicalize(&current_root).unwrap_or(current_root);
    let source = current_root.join("instances");
    let destination = target_root.join("instances");
    if target_root != current_root && (target_root.starts_with(&source) || source.starts_with(&destination)) {
        return Err("Der neue Speicherort darf nicht innerhalb des bisherigen Instanzordners liegen.".into());
    }
    let existing = load_storage_instances(&destination);
    let source_has_instances = !load_storage_instances(&source).is_empty();
    let adopting_existing = target_root != current_root && !existing.is_empty();
    if adopting_existing && source_has_instances {
        return Err("Der aktuelle und der ausgewählte Speicherort enthalten beide Instanzen. Wähle erst einen leeren Speicherort oder sichere die Daten, damit nichts überschrieben wird.".into());
    }
    if target_root != current_root && destination.exists() && fs::read_dir(&destination).map_err(|e| e.to_string())?.next().is_some() && !adopting_existing {
        return Err("Im Zielordner liegen Dateien, aber keine gültigen Modhaven-Instanzen. Bitte wähle einen anderen Ordner.".into());
    }
    if target_root != current_root && !adopting_existing && source.exists() {
        fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
        copy_folder_contents(&source, &destination).map_err(|e| format!("Daten konnten nicht vollständig kopiert werden: {e}"))?;
    }
    let instances = load_storage_instances(&destination);
    for info in &instances {
        let metadata = PathBuf::from(&info.path).join("modhaven-instance.json");
        fs::write(metadata, serde_json::to_vec_pretty(info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    if target_root != current_root {
        let marker = serde_json::json!({"format":"modhaven-storage","version":1});
        fs::write(target_root.join("modhaven-storage.json"), serde_json::to_vec_pretty(&marker).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        settings_set(&app, "storageRoot", Value::String(target_root.to_string_lossy().to_string()))?;
        if !adopting_existing && source.exists() { let _ = fs::remove_dir_all(&source); }
    } else {
        settings_set(&app, "storageRoot", Value::String(target_root.to_string_lossy().to_string()))?;
        fs::write(target_root.join("modhaven-storage.json"), b"{\"format\":\"modhaven-storage\",\"version\":1}").map_err(|e| e.to_string())?;
    }
    Ok(instances)
}

#[tauri::command]
fn create_instance(app: tauri::AppHandle, name: String, version: String, loader: String, loader_version: String) -> Result<InstanceInfo, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() { return Err("Bitte gib deiner Instanz einen Namen.".into()); }
    validate_folder_name(clean_name)?;
    let slug=safe_component(clean_name);
    if slug.is_empty(){return Err("Der Name enthält keine verwendbaren Zeichen.".into());}
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let id = format!("{slug}-{stamp}");
    let path = instances_root(&app)?.join(clean_name);
    if path.exists(){return Err("Es gibt bereits einen Instanzordner mit diesem Namen.".into());}
    let mods_path = path.join(".minecraft").join("mods");
    fs::create_dir_all(&mods_path).map_err(|e| format!("Instanzordner konnte nicht erstellt werden: {e}"))?;
    let info = InstanceInfo { id, name: clean_name.to_string(), version, loader, loader_version, project_id: String::new(), pack_version_id: String::new(), pack_version_label: String::new(), pack_source: String::new(), java_path: String::new(), min_memory_mb: default_min_memory(), max_memory_mb: default_max_memory(), auto_memory: true, author_memory_mb: None, source: "Eigenes Modpack".into(), path: path.to_string_lossy().to_string(), mods: Vec::new(), icon: String::new(), pre_command: String::new(), post_command: String::new(), wrapper_command: String::new(), java_args: String::new(), sync_options: false, environment_variables: BTreeMap::new(), display_mode: "default".into(), window_width: default_window_width(), window_height: default_window_height(), play_time_seconds: 0 };
    let json = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(path.join("modhaven-instance.json"), json).map_err(|e| e.to_string())?;
    fs::write(path.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\n", info.version, info.loader)).map_err(|e| e.to_string())?;
    Ok(info)
}

#[tauri::command]
async fn get_minecraft_versions() -> Result<Vec<MinecraftRelease>, String> {
    let response: Value = reqwest::Client::new().get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(response.get("versions").and_then(Value::as_array).into_iter().flatten().filter(|v| text(v,"type")=="release").map(|v| MinecraftRelease{id:text(v,"id"),release_time:text(v,"releaseTime")}).collect())
}

#[tauri::command]
fn rename_instance(app: tauri::AppHandle, instance_id: String, name: String, rename_folder: bool) -> Result<InstanceInfo, String> {
    let name=name.trim(); if name.is_empty() { return Err("Der Instanzname darf nicht leer sein.".into()); }
    let mut base=instance_path(&app,&instance_id)?;
    let manifest=base.join("modhaven-instance.json");
    let mut info:InstanceInfo=serde_json::from_slice(&fs::read(&manifest).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    info.name=name.to_string();
    if rename_folder {
        validate_folder_name(name)?;
        let destination=base.parent().unwrap_or(Path::new("")).join(name);
        if destination!=base&&destination.exists(){return Err("Ein Ordner mit diesem Namen ist bereits vorhanden.".into());}
        if destination!=base { fs::rename(&base,&destination).map_err(|e|format!("Instanzordner konnte nicht umbenannt werden: {e}"))?; base=destination; }
        info.path=base.to_string_lossy().to_string();
    }
    fs::write(base.join("modhaven-instance.json"),serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    fs::write(base.join("pack-info.txt"),format!("Name: {}\nMinecraft: {}\nLoader: {} {}\n",info.name,info.version,info.loader,info.loader_version)).map_err(|e|e.to_string())?;
    Ok(info)
}

#[tauri::command]
fn save_instance_settings(app: tauri::AppHandle, instance_id: String, java_path: String, min_memory_mb: u32, max_memory_mb: u32, auto_memory: bool, pre_command: String, post_command: String, wrapper_command: String, java_args: String, environment_variables: BTreeMap<String, String>, display_mode: String, window_width: u32, window_height: u32, sync_options: bool) -> Result<InstanceInfo, String> {
    if !(512..=32768).contains(&min_memory_mb) || !(1024..=65536).contains(&max_memory_mb) || min_memory_mb > max_memory_mb {
        return Err("Der Arbeitsspeicher muss zwischen 512 MB und 32 GB (Minimum) sowie 1 und 64 GB (Maximum) liegen; das Minimum darf nicht größer als das Maximum sein.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let launch_settings = LaunchSettings { pre_command: pre_command.clone(), post_command: post_command.clone(), wrapper_command: wrapper_command.clone(), environment_variables: environment_variables.clone(), hide_window_when_game_runs: false, java_args: java_args.clone() };
    validate_launch_settings(&launch_settings)?;
    if !matches!(display_mode.as_str(), "default" | "fullscreen" | "windowed") { return Err("Unbekannter Minecraft-Anzeigemodus.".into()); }
    if display_mode == "windowed" && (!(640..=7680).contains(&window_width) || !(480..=4320).contains(&window_height)) { return Err("Die Fenstergröße muss mindestens 640 × 480 und höchstens 7680 × 4320 Pixel betragen.".into()); }
    let java_path = java_path.trim();
    if !java_path.is_empty() {
        let (_, major) = inspect_java(Path::new(java_path)).ok_or_else(|| "Die ausgewählte Datei ist keine startbare Java-Installation.".to_string())?;
        let required = required_java(&info.version);
        if major < required { return Err(format!("Diese Instanz benötigt Java {required} oder neuer. Die ausgewählte Installation ist Java {major}.")); }
    }
    info.java_path = java_path.to_string();
    info.min_memory_mb = min_memory_mb;
    info.max_memory_mb = max_memory_mb;
    info.auto_memory = auto_memory;
    info.pre_command = pre_command;
    info.post_command = post_command;
    info.wrapper_command = wrapper_command;
    info.java_args = java_args;
    info.sync_options = sync_options;
    info.environment_variables = environment_variables;
    info.display_mode = display_mode;
    info.window_width = window_width;
    info.window_height = window_height;
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(info)
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out=String::with_capacity(bytes.len().div_ceil(3)*4);
    for chunk in bytes.chunks(3) {
        let a=chunk[0] as u32; let b=*chunk.get(1).unwrap_or(&0) as u32; let c=*chunk.get(2).unwrap_or(&0) as u32;
        let value=(a<<16)|(b<<8)|c;
        for i in 0..4 { out.push(if i>chunk.len() { '=' } else { TABLE[((value>>(18-6*i))&63) as usize] as char }); }
    }
    out
}

#[tauri::command]
fn set_instance_icon(app: tauri::AppHandle, instance_id: String, image_path: String) -> Result<InstanceInfo,String> {
    let base=instance_path(&app,&instance_id)?;
    let source=PathBuf::from(image_path);
    let ext=source.extension().and_then(|s|s.to_str()).unwrap_or("").to_lowercase();
    let mime=match ext.as_str(){"png"=>"image/png","jpg"|"jpeg"=>"image/jpeg","webp"=>"image/webp","ico"=>"image/vnd.microsoft.icon",_=>return Err("Bitte wähle ein PNG-, JPG-, WEBP- oder ICO-Bild.".into())};
    let bytes=fs::read(&source).map_err(|e|format!("Bild konnte nicht gelesen werden: {e}"))?;
    if bytes.is_empty() || bytes.len()>2*1024*1024 { return Err("Das Icon muss kleiner als 2 MB sein.".into()); }
    let manifest=base.join("modhaven-instance.json");
    let mut info:InstanceInfo=serde_json::from_slice(&fs::read(&manifest).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    for entry in fs::read_dir(&base).map_err(|e|e.to_string())?.flatten() {
        let path=entry.path();
        if entry.file_name().to_string_lossy().starts_with("instance-icon.") { let _=fs::remove_file(path); }
    }
    info.icon=format!("data:{mime};base64,{}",encode_base64(&bytes));
    fs::write(&manifest,serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(info)
}

#[tauri::command]
async fn get_loader_versions(minecraft_version: String, loader: String) -> Result<Vec<LoaderRelease>, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let versions: Vec<LoaderRelease> = match loader.as_str() {
        "fabric" | "quilt" => {
            let base = if loader == "fabric" { "https://meta.fabricmc.net/v2/versions/loader/" } else { "https://meta.quiltmc.org/v3/versions/loader/" };
            let value: Value = client.get(format!("{base}{minecraft_version}")).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            value.as_array().into_iter().flatten().filter_map(|v| {
                let ver = v.get("loader").map(|l| text(l, "version")).unwrap_or_default();
                (!ver.is_empty()).then_some(LoaderRelease { version: ver, recommended: false })
            }).take(40).collect()
        }
        "forge" => {
            let value: Value = client.get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            let promos = value.get("promos").unwrap_or(&Value::Null);
            let recommended = text(promos, &format!("{minecraft_version}-recommended"));
            let latest = text(promos, &format!("{minecraft_version}-latest"));
            let mut values = Vec::new();
            for ver in [recommended.as_str(), latest.as_str()] { if !ver.is_empty() && !values.iter().any(|v: &LoaderRelease| v.version == ver) { values.push(LoaderRelease { version: ver.into(), recommended: ver == recommended }); } }
            values
        }
        "neoforge" => {
            let minor = minecraft_version.split('.').skip(1).take(2).collect::<Vec<_>>().join(".");
            let xml = client.get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
            let mut found: Vec<String> = xml.split("<version>").skip(1).filter_map(|s| s.split("</version>").next()).filter(|v| v.starts_with(&format!("{minor}."))).map(str::to_string).collect();
            found.sort(); found.reverse(); found.dedup(); found.truncate(40);
            found.into_iter().enumerate().map(|(i, version)| LoaderRelease { version, recommended: i == 0 }).collect()
        }
        _ => return Err("Unbekannter Modloader.".into()),
    };
    if versions.is_empty() { return Err("Für diese Minecraft-Version wurden keine Loader-Versionen gefunden.".into()); }
    Ok(versions)
}

#[tauri::command]
async fn get_pack_versions(pack: Pack, curseforge_key: String) -> Result<Vec<PackRelease>, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    if pack.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", pack.id)).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let mut releases=data.as_array().into_iter().flatten().filter(|v| v.get("files").and_then(Value::as_array).map(|fs| fs.iter().any(|f| text(f,"filename").to_lowercase().ends_with(".mrpack"))).unwrap_or(false)).map(|v| {
            let deps=v.get("dependencies").unwrap_or(&Value::Null);
            let loader=["fabric-loader","forge","neoforge","quilt-loader"].iter().find_map(|k| { let x=text(deps,k); (!x.is_empty()).then_some(format!("{k} {x}")) }).unwrap_or_default();
            PackRelease { id:text(v,"id"), label:if text(v,"name").is_empty(){text(v,"version_number")}else{text(v,"name")}, game_version:v.get("game_versions").and_then(Value::as_array).and_then(|a|a.first()).and_then(Value::as_str).unwrap_or_default().into(), loader, loader_version:String::new(), released_at:text(v,"date_published") }
        }).collect::<Vec<_>>();
        releases.sort_by(|a,b| b.released_at.cmp(&a.released_at));
        return Ok(releases);
    }
    if curseforge_key.trim().is_empty() { return Err("Verbinde CurseForge, um Pack-Versionen zu laden.".into()); }
    let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50",pack.id)).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    let mut releases=data.get("data").and_then(Value::as_array).into_iter().flatten().filter(|f|text(f,"fileName").to_lowercase().ends_with(".zip")).map(|f| {
        let id=f.get("id").map(Value::to_string).unwrap_or_default();
        let idx=f.get("sortableGameVersion").and_then(Value::as_array).and_then(|a|a.first()).unwrap_or(&Value::Null);
        let game=f.get("gameVersions").and_then(Value::as_array).and_then(|a|a.iter().find_map(Value::as_str).map(str::to_string)).unwrap_or_default();
        let loader=idx.get("gameVersion").and_then(Value::as_str).unwrap_or("").to_string();
        PackRelease { id, label:if text(f,"displayName").is_empty(){text(f,"fileName")}else{text(f,"displayName")}, game_version:game, loader, loader_version:String::new(), released_at:text(f,"fileDate") }
    }).collect::<Vec<_>>();
    releases.sort_by(|a,b| b.released_at.cmp(&a.released_at));
    Ok(releases)
}

#[tauri::command]
async fn check_pack_update(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<PackUpdate>, String> {
    let base = instance_path(&app, &instance_id)?;
    let data = fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?;
    let info: InstanceInfo = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let pack_source = if info.pack_source.is_empty() { info.source.clone() } else { info.pack_source.clone() };
    if !["Modrinth", "CurseForge"].contains(&pack_source.as_str()) || info.project_id.is_empty() {
        return Err("Für diese Instanz sind keine Modpack-Projektdaten gespeichert. Sie muss neu installiert werden, damit Modhaven Updates zuordnen kann.".into());
    }
    if info.pack_version_id.is_empty() { return Err("Die installierte Pack-Version ist nicht gespeichert. Modhaven kann Updates für diese Instanz nicht zuordnen.".into()); }
    let pack = Pack { source:pack_source.clone(), id:info.project_id.clone(), slug:String::new(), title:info.name.clone(), description:String::new(), icon:String::new(), url:String::new(), downloads:0, version:info.version.clone(), loader:info.loader.clone(), score:0 };
    let releases = get_pack_versions(pack, curseforge_key).await?;
    let Some(latest) = releases.first() else { return Ok(None); };
    if latest.id == info.pack_version_id { return Ok(None); }
    Ok(Some(PackUpdate { instance_id, current_label:if !info.pack_version_label.is_empty(){info.pack_version_label.clone()}else{releases.iter().find(|r| r.id == info.pack_version_id).map(|r| r.label.clone()).unwrap_or_else(|| info.pack_version_id.clone())}, latest_label:latest.label.clone(), game_version:latest.game_version.clone(), loader:latest.loader.clone() }))
}

async fn pack_archive_url(client: &reqwest::Client, pack: &Pack, key: &str, selected_id: &str) -> Result<String, String> {
    if pack.source == "Modrinth" {
        let versions: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", pack.id)).send().await
            .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        for version in versions.as_array().into_iter().flatten().filter(|v| selected_id.is_empty() || text(v,"id") == selected_id) {
            if let Some(files) = version.get("files").and_then(Value::as_array) {
                if let Some(file) = files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(".mrpack")) {
                    let url = text(file, "url"); if !url.is_empty() { return Ok(url); }
                }
            }
        }
        return Err("Modrinth hat kein .mrpack-Archiv für dieses Pack gefunden.".into());
    }
    if key.trim().is_empty() { return Err("Zum Installieren von CurseForge-Packs zuerst einen API-Key verbinden.".into()); }
    let response: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50", pack.id)).header("x-api-key", key).send().await
        .map_err(|e| format!("CurseForge: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let files = response.get("data").and_then(Value::as_array).ok_or("CurseForge hat keine Pack-Dateien zurückgegeben.")?;
    for file in files.iter().filter(|f| selected_id.is_empty() || f.get("id").map(Value::to_string).as_deref() == Some(selected_id)) {
        if !text(file, "fileName").to_lowercase().ends_with(".zip") { continue; }
        check_curseforge_file_available(file, "dieses Modpack")?;
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let response = client.get(format!("https://api.curseforge.com/v1/mods/{}/files/{file_id}/download-url", pack.id)).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
            if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "dieses Modpack")); }
            let result: Value = response.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok(url); }
    }
    Err("CurseForge stellt für diese Modpack-Version keinen Download-Link bereit. Wenn der Autor Drittanbieter-Downloads gesperrt hat, kann Modhaven diese Sperre nicht umgehen.".into())
}

fn extract_zip(bytes: &[u8], destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Pack-Archiv ist ungültig: {e}"))?;
    let mut total_size = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        total_size = total_size.saturating_add(entry.size());
        if total_size > 32 * 1024 * 1024 * 1024 { return Err("Das Archiv ist zu groß; maximal 32 GB entpackte Daten sind erlaubt.".into()); }
        let relative = entry.enclosed_name().ok_or("Das Pack-Archiv enthält einen unsicheren Dateipfad.")?.to_path_buf();
        let target = destination.join(relative);
        if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Legt Bytes im gemeinsamen Mod-Cache ab und bindet sie als Hardlink (sonst Kopie) ein.
fn link_or_copy(cached: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    // Zieldatei zuerst entfernen: sonst würde eine geteilte Datei überschrieben.
    let _ = fs::remove_file(target);
    if fs::hard_link(cached, target).is_ok() { return Ok(()); }
    fs::copy(cached, target).map(|_| ()).map_err(|e| e.to_string())
}

fn cache_key(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

fn cached_mod_path(cache: Option<&Path>, key: &str) -> Option<PathBuf> {
    let dir = cache?;
    if key.is_empty() { return None; }
    let path = dir.join(format!("{}.jar", cache_key(key)));
    if path.metadata().map(|m| m.len() > 0).unwrap_or(false) { Some(path) } else { None }
}

fn store_mod_bytes(cache: Option<&Path>, key: &str, bytes: &[u8], target: &Path) -> Result<(), String> {
    if let (Some(dir), false) = (cache, key.is_empty()) {
        if fs::create_dir_all(dir).is_ok() {
            let cached = dir.join(format!("{}.jar", cache_key(key)));
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            let part = dir.join(format!("{}.{nanos}.part", cache_key(key)));
            if fs::write(&part, bytes).is_ok() {
                if fs::rename(&part, &cached).is_err() { let _ = fs::remove_file(&part); }
                if cached.is_file() { return link_or_copy(&cached, target); }
            }
        }
    }
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let _ = fs::remove_file(target);
    fs::write(target, bytes).map_err(|e| e.to_string())
}

/// Zielpfad für eine heruntergeladene Mod: echter Dateiname (URL-dekodiert, bereinigt),
/// sonst ProjektID-DateiID.jar. Bei Namensgleichheit wird die Datei-ID angehängt.
fn pick_mod_target(mods_dir: &Path, raw_name: &str, project_id: &str, file_id: &str) -> PathBuf {
    let bytes = raw_name.as_bytes();
    let mut decoded: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(value) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                decoded.push(value);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let name: String = String::from_utf8_lossy(&decoded).chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect::<String>().trim().to_string();
    let numeric = mods_dir.join(format!("{project_id}-{file_id}.jar"));
    let lower_name = name.to_ascii_lowercase();
    if name.is_empty() || name.starts_with('.') || !(lower_name.ends_with(".jar") || lower_name.ends_with(".zip")) { return numeric; }
    let candidate = mods_dir.join(&name);
    if candidate.exists() {
        let stem = &name[..name.len() - 4];
        return mods_dir.join(format!("{stem}-{file_id}.jar"));
    }
    candidate
}

/// Dateiname einer CurseForge-Datei (API-Abfrage).
async fn cf_file_name(client: &reqwest::Client, key: &str, project_id: &str, file_id: &str) -> Option<String> {
    let value: Value = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}")).header("x-api-key", key).send().await.ok()?.json().await.ok()?;
    let name = text(value.get("data")?, "fileName");
    if name.is_empty() { None } else { Some(name) }
}

/// Zielordner fuer eine heruntergeladene Datei: .zip -> resourcepacks bzw. shaderpacks, sonst mods.
async fn cf_target_dir(client: &reqwest::Client, key: &str, project_id: &str, minecraft_dir: &Path, mods_dir: &Path, name: &str) -> PathBuf {
    if !name.to_ascii_lowercase().ends_with(".zip") { return mods_dir.to_path_buf(); }
    let class_id = async {
        let value: Value = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}")).header("x-api-key", key).send().await.ok()?.json().await.ok()?;
        value.get("data")?.get("classId")?.as_u64()
    }.await.unwrap_or(0);
    let dir = minecraft_dir.join(if class_id == 6552 { "shaderpacks" } else { "resourcepacks" });
    let _ = fs::create_dir_all(&dir);
    dir
}

fn content_dir(base: &Path, kind: &str) -> PathBuf {
    base.join(".minecraft").join(match kind { "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => "mods" })
}

fn copy_folder_contents(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.exists() { return Ok(()); }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path(); let to = destination.join(entry.file_name());
        if from.is_dir() { copy_folder_contents(&from, &to)?; }
        else if from.is_file() { let _ = fs::remove_file(&to); fs::copy(from, to).map_err(|e| e.to_string())?; }
    }
    Ok(())
}

fn export_instance_tree(root: &Path, current: &Path, archive: &mut zip::ZipWriter<fs::File>, options: zip::write::SimpleFileOptions, prefix: &str) -> Result<(), String> {
    for entry in fs::read_dir(current).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_symlink() { continue; }
        let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
        if relative.components().next().and_then(|c| c.as_os_str().to_str()).map(|name| matches!(name.to_ascii_lowercase().as_str(), "assets" | "libraries" | "versions" | "logs" | "crash-reports" | "natives" | "webcache" | "runtime" | "cache")) == Some(true) { continue; }
        if file_type.is_dir() { export_instance_tree(root, &path, archive, options, prefix)?; }
        else if file_type.is_file() {
            let name = format!("{prefix}{}", relative.to_string_lossy().replace('\\', "/"));
            archive.start_file(name, options).map_err(|e| e.to_string())?;
            let mut input = fs::File::open(path).map_err(|e| e.to_string())?;
            std::io::copy(&mut input, archive).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
fn export_instance_archive(app: tauri::AppHandle, instance_id: String, destination: String) -> Result<(), String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?;
    let minecraft = base.join(".minecraft");
    let file = fs::File::create(&destination).map_err(|e| format!("Exportdatei konnte nicht erstellt werden: {e}"))?;
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    archive.add_directory(".minecraft/", options).map_err(|e| e.to_string())?;
    archive.start_file("modhaven-instance.json", options).map_err(|e| e.to_string())?;
    archive.write_all(&manifest).map_err(|e| e.to_string())?;
    if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, ".minecraft/")?; }
    archive.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn export_instance_pack(app: tauri::AppHandle, instance_id: String, destination: String, format: String) -> Result<(), String> {
    let base = instance_path(&app, &instance_id)?;
    let info: InstanceInfo = serde_json::from_slice(&fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let minecraft = base.join(".minecraft");
    let file = fs::File::create(&destination).map_err(|e| format!("Exportdatei konnte nicht erstellt werden: {e}"))?;
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    match format.as_str() {
        "modrinth" => {
            let mut dependencies = serde_json::Map::new();
            dependencies.insert("minecraft".into(), Value::String(info.version.clone()));
            let loader_key = match info.loader.to_lowercase().as_str() { "forge" => "forge", "neoforge" => "neoforge", "fabric" => "fabric-loader", "quilt" => "quilt-loader", _ => "" };
            if !loader_key.is_empty() && !info.loader_version.is_empty() { dependencies.insert(loader_key.into(), Value::String(info.loader_version.clone())); }
            let summary = info.author_memory_mb.map(|mb| format!("Modhaven export · Author recommended memory: {mb} MB")).unwrap_or_else(|| "Exported with Modhaven".into());
            let index = serde_json::json!({"formatVersion":1,"game":"minecraft","versionId":format!("{}-{}",safe_component(&info.name),safe_component(&info.version)),"name":info.name,"summary":summary,"files":[],"dependencies":dependencies});
            archive.start_file("modrinth.index.json", options).map_err(|e| e.to_string())?;
            archive.write_all(&serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, "overrides/")?; }
        }
        "curseforge" => {
            let mut mod_loaders = Vec::new();
            let loader = match info.loader.to_lowercase().as_str() { "forge" => "forge", "neoforge" => "neoforge", "fabric" => "fabric", "quilt" => "quilt", _ => "" };
            if !loader.is_empty() && !info.loader_version.is_empty() { mod_loaders.push(serde_json::json!({"id":format!("{loader}-{}",info.loader_version),"primary":true})); }
            let mut minecraft_manifest = serde_json::json!({"version":info.version,"modLoaders":mod_loaders});
            if let Some(recommended) = info.author_memory_mb { minecraft_manifest["recommendedRam"] = serde_json::json!(recommended); }
            let manifest = serde_json::json!({"minecraft":minecraft_manifest,"manifestType":"minecraftModpack","manifestVersion":1,"name":info.name,"version":"1.0.0","author":"Modhaven user","files":[],"overrides":"overrides"});
            archive.start_file("manifest.json", options).map_err(|e| e.to_string())?;
            archive.write_all(&serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, "overrides/")?; }
        }
        _ => return Err("Unbekanntes Exportformat.".into()),
    }
    archive.finish().map_err(|e| e.to_string())?;
    Ok(())
}

fn import_modhaven_instance_archive(app: tauri::AppHandle, archive_path: String) -> Result<InstanceInfo, String> {
    let archive_file = fs::File::open(&archive_path).map_err(|e| format!("Datei konnte nicht geöffnet werden: {e}"))?;
    let mut archive = zip::ZipArchive::new(archive_file).map_err(|e| format!("Die Datei ist kein gültiges Modhaven-Archiv: {e}"))?;
    let root = instances_root(&app)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let stage = root.join(format!(".import-{stamp}"));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let result = (|| -> Result<InstanceInfo, String> {
        let mut total_size = 0u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            total_size = total_size.saturating_add(entry.size());
            if total_size > 32 * 1024 * 1024 * 1024 { return Err("Das Archiv ist zu groß; maximal 32 GB entpackte Instanzdaten sind erlaubt.".into()); }
            let relative = entry.enclosed_name().ok_or("Das Archiv enthält einen unsicheren Dateipfad.")?.to_path_buf();
            let target = stage.join(relative);
            if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
            if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
        }
        if !stage.join(".minecraft").is_dir() { return Err("Das Archiv enthält keine Modhaven-Instanzdaten.".into()); }
        let manifest = stage.join("modhaven-instance.json");
        let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|_| "Im Archiv fehlt die Modhaven-Instanzbeschreibung.")?).map_err(|e| format!("Die Instanzbeschreibung ist ungültig: {e}"))?;
        let original_name = if info.name.trim().is_empty() { "Importierte Instanz".to_string() } else { info.name.trim().to_string() };
        validate_folder_name(&original_name)?;
        let mut name = original_name.clone();
        let mut suffix = 2;
        while root.join(&name).exists() { name = format!("{original_name} ({suffix})"); suffix += 1; }
        validate_folder_name(&name)?;
        let id = format!("{}-{stamp}", safe_component(&name));
        let destination = root.join(&name);
        info.id = id;
        info.name = name;
        info.path = destination.to_string_lossy().to_string();
        info.java_path.clear();
        fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(&stage, &destination).map_err(|e| format!("Importierte Instanz konnte nicht abgelegt werden: {e}"))?;
        Ok(info)
    })();
    if result.is_err() { let _ = fs::remove_dir_all(&stage); }
    result
}

async fn import_modrinth_pack(app: &tauri::AppHandle, client: &reqwest::Client, stage: &Path, instance_path: &Path) -> Result<(String, String), String> {
    let index_path = stage.join("modrinth.index.json");
    let index: Value = serde_json::from_slice(&fs::read(&index_path).map_err(|_| "Das Modrinth-Archiv enthält keine Indexdatei.")?).map_err(|e| e.to_string())?;
    let dependencies = index.get("dependencies").unwrap_or(&Value::Null);
    let minecraft = text(dependencies, "minecraft");
    let loader = ["fabric-loader", "forge", "neoforge", "quilt-loader"].iter().find_map(|name| {
        let value = text(dependencies, name); if value.is_empty() { None } else { Some(format!("{name} {value}")) }
    }).unwrap_or_default();
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let total_files = index.get("files").and_then(Value::as_array).into_iter().flatten()
        .filter(|f| text(f.get("env").unwrap_or(&Value::Null), "client") != "unsupported" && f.get("downloads").and_then(Value::as_array).is_some_and(|d| !d.is_empty()))
        .count() as u64;
    let mut done_files = 0u64;
    emit_pack_progress(app, "mods", "", 0, total_files);
    let cache_dir: Option<PathBuf> = shared_minecraft_dir(app).ok().map(|d| d.join("mod-cache"));
    let mut jobs: Vec<(String, PathBuf, String, String)> = Vec::new();
    for file in index.get("files").and_then(Value::as_array).into_iter().flatten() {
        if text(file.get("env").unwrap_or(&Value::Null), "client") == "unsupported" { continue; }
        let relative = text(file, "path");
        let relative_path = Path::new(&relative);
        if relative.is_empty() || relative_path.is_absolute() || relative_path.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)) {
            return Err("Das Modrinth-Archiv enthält einen unsicheren Dateipfad.".into());
        }
        let Some(url) = file.get("downloads").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str) else { continue; };
        let parsed_url = reqwest::Url::parse(url).map_err(|_| "Das Modrinth-Archiv enthält eine ungültige Download-Adresse.")?;
        let host = parsed_url.host_str().unwrap_or_default();
        if parsed_url.scheme() != "https" || !(host == "cdn.modrinth.com" || host == "github.com" || host.ends_with(".github.com") || host == "raw.githubusercontent.com" || host == "gitlab.com" || host.ends_with(".gitlab.com")) {
            return Err(format!("Der Download-Host {host} ist in einem Modrinth-Archiv nicht zugelassen."));
        }
        let target = minecraft_dir.join(relative_path);
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let label = relative_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let key = text(file.get("hashes").unwrap_or(&Value::Null), "sha1");
        jobs.push((url.to_string(), target, label, if key.is_empty() { key } else { format!("mr-{key}") }));
    }
    let mut downloads = stream::iter(jobs.into_iter().map(|(url, target, label, key)| {
        let client = client.clone();
        let cache = cache_dir.clone();
        async move {
            let mut last = String::new();
            for _ in 0..3 {
                let attempt: Result<(), String> = async {
                    if let Some(cached) = cached_mod_path(cache.as_deref(), &key) {
                        if link_or_copy(&cached, &target).is_ok() { return Ok(()); }
                    }
                    let response = client.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                    store_mod_bytes(cache.as_deref(), &key, &bytes, &target)
                }.await;
                match attempt { Ok(()) => return (label, Ok(())), Err(e) => last = e }
            }
            (label, Err(last))
        }
    })).buffer_unordered(8);
    while let Some((label, result)) = downloads.next().await {
        result?;
        done_files += 1;
        emit_pack_progress(app, "mods", &label, done_files, total_files);
    }
    copy_folder_contents(&stage.join("overrides"), &minecraft_dir)?;
    copy_folder_contents(&stage.join("client-overrides"), &minecraft_dir)?;
    Ok((minecraft, loader))
}

async fn import_curseforge_pack(app: &tauri::AppHandle, client: &reqwest::Client, stage: &Path, instance_path: &Path, key: &str) -> Result<(String, String), String> {
    let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|_| "Das CurseForge-Archiv enthält keine manifest.json.")?).map_err(|e| e.to_string())?;
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let overrides = text(&manifest, "overrides"); if !overrides.is_empty() { copy_folder_contents(&stage.join(safe_archive_subpath(&overrides)?), &minecraft_dir)?; }
    let mods_dir = minecraft_dir.join("mods"); fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let total_files = manifest.get("files").and_then(Value::as_array).into_iter().flatten()
        .filter(|f| f.get("required").and_then(Value::as_bool) != Some(false)).count() as u64;
    let mut done_files = 0u64;
    emit_pack_progress(app, "mods", "", 0, total_files);
    let cache_dir: Option<PathBuf> = shared_minecraft_dir(app).ok().map(|d| d.join("mod-cache"));
    let blocked: std::sync::Arc<Mutex<Vec<String>>> = Default::default();
    let mut jobs: Vec<(String, String)> = Vec::new();
    for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
        if file.get("required").and_then(Value::as_bool) == Some(false) { continue; }
        let project_id = file.get("projectID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        let file_id = file.get("fileID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        if project_id.is_empty() || file_id.is_empty() { continue; }
        if key.trim().is_empty() { return Err("Dieses CurseForge-Archiv verweist auf Downloads. Verbinde zuerst deinen CurseForge-API-Key; Dateien im Ordner overrides funktionieren auch ohne Key.".into()); }
        jobs.push((project_id, file_id));
    }
    let mut downloads = stream::iter(jobs.into_iter().map(|(project_id, file_id)| {
        let client = client.clone();
        let mods_dir = mods_dir.clone();
        let minecraft_dir = minecraft_dir.clone();
        let cache = cache_dir.clone();
        let blocked = blocked.clone();
        async move {
            let mut last = String::new();
            let mut label = format!("{project_id}-{file_id}.jar");
            let cf_key = format!("cf-{project_id}-{file_id}");
            if let Some(cached) = cached_mod_path(cache.as_deref(), &cf_key) {
                let mut saved = cache.as_deref().and_then(|d| fs::read_to_string(d.join(format!("{}.name", cache_key(&cf_key)))).ok()).unwrap_or_default();
                if saved.trim().is_empty() {
                    if let Some(real) = cf_file_name(&client, key, &project_id, &file_id).await {
                        if let Some(dir) = cache.as_deref() { let _ = fs::write(dir.join(format!("{}.name", cache_key(&cf_key))), &real); }
                        saved = real;
                    }
                }
                let target_dir = cf_target_dir(&client, key, &project_id, &minecraft_dir, &mods_dir, &saved).await;
                let target = pick_mod_target(&target_dir, &saved, &project_id, &file_id);
                if link_or_copy(&cached, &target).is_ok() { return (label, Ok(())); }
            }
            for _ in 0..3 {
                let attempt: Result<Option<String>, String> = async {
                    let result_response = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}/download-url")).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
                    if result_response.status().as_u16() == 403 { return Ok(None); }
                    if !result_response.status().is_success() { return Err(curseforge_download_error(result_response.status(), "eine Modpack-Datei")); }
                    let result: Value = result_response.json().await.map_err(|e| e.to_string())?;
                    let Some(url) = result.get("data").and_then(Value::as_str) else { return Ok(None); };
                    let name = url.rsplit('/').next().unwrap_or_default().to_string();
                    let response = client.get(url).send().await.map_err(|e| e.to_string())?;
                    if response.status().as_u16() == 403 { return Ok(None); }
                    if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "eine Modpack-Datei")); }
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                    let target_dir = cf_target_dir(&client, key, &project_id, &minecraft_dir, &mods_dir, &name).await;
                    let target = pick_mod_target(&target_dir, &name, &project_id, &file_id);
                    store_mod_bytes(cache.as_deref(), &cf_key, &bytes, &target)?;
                    if let Some(dir) = cache.as_deref() { let _ = fs::write(dir.join(format!("{}.name", cache_key(&cf_key))), &name); }
                    Ok(Some(name))
                }.await;
                match attempt {
                    Ok(name) => {
                        match name {
                            Some(n) => label = n,
                            None => { if let Ok(mut list) = blocked.lock() { list.push(format!("{project_id}:{file_id}")); } }
                        }
                        return (label, Ok(()));
                    }
                    Err(e) => last = e,
                }
            }
            (label, Err(last))
        }
    })).buffer_unordered(8);
    while let Some((label, result)) = downloads.next().await {
        result?;
        done_files += 1;
        emit_pack_progress(app, "mods", &label, done_files, total_files);
    }
    let blocked_list = blocked.lock().map(|list| list.clone()).unwrap_or_default();
    if !blocked_list.is_empty() {
        let mut content = String::from("Diese Mods erlauben keinen Download über Drittanbieter-Launcher.\r\nLade sie auf curseforge.com herunter (Dateien-Reiter, Datei-ID beachten) und lege sie in den Ordner mods.\r\n\r\n");
        let mut details: Vec<Value> = Vec::new();
        for entry in &blocked_list {
            let (pid, fid) = entry.split_once(':').unwrap_or((entry.as_str(), ""));
            let mut name = String::new();
            let mut file_name = String::new();
            let mut fingerprint = 0u64;
            let mut kind = "mod";
            let mut url = format!("https://www.curseforge.com/projects/{pid}");
            if let Ok(resp) = client.get(format!("https://api.curseforge.com/v1/mods/{pid}/files/{fid}")).header("x-api-key", key).send().await {
                if let Ok(v) = resp.json::<Value>().await { let data = v.get("data").unwrap_or(&Value::Null); file_name = text(data, "fileName"); fingerprint = data.get("fileFingerprint").and_then(Value::as_u64).unwrap_or(0); }
            }
            if let Ok(resp) = client.get(format!("https://api.curseforge.com/v1/mods/{pid}")).header("x-api-key", key).send().await {
                if let Ok(v) = resp.json::<Value>().await {
                    let data = v.get("data").unwrap_or(&Value::Null);
                    name = text(data, "name");
                    kind = match data.get("classId").and_then(Value::as_u64) { Some(12) => "resourcepack", Some(6552) => "shader", _ => "mod" };
                    let site = text(data.get("links").unwrap_or(&Value::Null), "websiteUrl");
                    if !site.is_empty() { url = format!("{}/files/{fid}", site.trim_end_matches('/')); }
                }
            }
            content.push_str(&format!("{} - {}\r\n", if name.is_empty() { pid.to_string() } else { name.clone() }, url));
            details.push(serde_json::json!({ "projectId": pid, "fileId": fid, "name": name, "fileName": file_name, "url": url, "fingerprint": fingerprint, "kind": kind }));
        }
        let _ = fs::write(instance_path.join("modhaven-blocked-mods.json"), serde_json::to_vec_pretty(&details).unwrap_or_default());
        let _ = fs::write(minecraft_dir.join("fehlende-mods.txt"), content);
        let _ = app.emit("pack-install-warning", serde_json::json!({
            "message": format!("{} Mod(s) sind vom Autor für Launcher gesperrt und fehlen. Siehe fehlende-mods.txt im Instanzordner.", blocked_list.len())
        }));
    }
    let minecraft = text(manifest.get("minecraft").unwrap_or(&Value::Null), "version");
    let loader = manifest.get("minecraft").and_then(|m| m.get("modLoaders")).and_then(Value::as_array).and_then(|a| a.first()).map(|v| text(v, "id")).unwrap_or_default();
    Ok((minecraft, loader))
}

fn safe_archive_subpath(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty() || path.is_absolute() || path.components().any(|component| matches!(component, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)) {
        return Err("Das Archiv enthält einen unsicheren Ordnerpfad.".into());
    }
    Ok(path.to_path_buf())
}

fn parse_imported_loader(raw: &str) -> (String, String) {
    let value = raw.trim();
    let lower = value.to_lowercase();
    let (name, prefix) = if lower.starts_with("neoforge") { ("NeoForge", "neoforge") }
        else if lower.starts_with("fabric") { ("Fabric", "fabric") }
        else if lower.starts_with("quilt") { ("Quilt", "quilt") }
        else if lower.starts_with("forge") { ("Forge", "forge") }
        else { ("Vanilla", "") };
    let version = value.split_whitespace().last().unwrap_or(value).trim_start_matches(&format!("{prefix}-")).trim_start_matches(&format!("{prefix}_" )).to_string();
    (name.into(), if prefix.is_empty() { String::new() } else { version })
}

#[tauri::command]
async fn import_instance_archive(app: tauri::AppHandle, archive_path: String, curseforge_key: String) -> Result<InstanceInfo, String> {
    let bytes = fs::read(&archive_path).map_err(|e| format!("Datei konnte nicht geöffnet werden: {e}"))?;
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|e| format!("Die Datei ist kein gültiges Modpack-Archiv: {e}"))?;
    let has_modhaven_manifest = (0..archive.len()).any(|i| archive.by_index(i).ok().is_some_and(|entry| entry.name() == "modhaven-instance.json"));
    drop(archive);
    if has_modhaven_manifest { return import_modhaven_instance_archive(app, archive_path); }

    let root = instances_root(&app)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let stage = root.join(format!(".import-pack-{stamp}"));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let imported = async {
        emit_pack_progress(&app, "extract", "", 0, 0);
        extract_zip(&bytes, &stage)?;
        let is_modrinth = stage.join("modrinth.index.json").is_file();
        let is_curseforge = stage.join("manifest.json").is_file();
        if !is_modrinth && !is_curseforge { return Err("Das Archiv enthält weder modrinth.index.json noch manifest.json.".to_string()); }
        let (source_name, requested_name, requested_version, author_memory_mb) = if is_modrinth {
            let index: Value = serde_json::from_slice(&fs::read(stage.join("modrinth.index.json")).map_err(|e| e.to_string())?).map_err(|e| format!("Modrinth-Index ist ungültig: {e}"))?;
            let memory = index.get("modhaven").and_then(|v| v.get("recommendedMemoryMb")).and_then(Value::as_u64).map(|v| v as u32).or_else(|| parse_author_memory_mb(&text(&index, "summary")));
            ("Modrinth", text(&index, "name"), text(index.get("dependencies").unwrap_or(&Value::Null), "minecraft"), memory)
        } else {
            let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| format!("CurseForge-Manifest ist ungültig: {e}"))?;
            if text(&manifest, "manifestType") != "minecraftModpack" { return Err("Die manifest.json gehört nicht zu einem Minecraft-Modpack.".into()); }
            ("CurseForge", text(&manifest, "name"), text(manifest.get("minecraft").unwrap_or(&Value::Null), "version"), curseforge_manifest_memory_mb(&manifest))
        };
        if requested_version.is_empty() { return Err("Im Modpack fehlt die Minecraft-Version.".into()); }
        let path_stem = Path::new(&archive_path).file_stem().and_then(|s| s.to_str()).unwrap_or("Importiertes Modpack");
        let original_name = if requested_name.trim().is_empty() { path_stem } else { requested_name.trim() };
        validate_folder_name(original_name)?;
        let mut name = original_name.to_string(); let mut suffix = 2;
        while root.join(&name).exists() { name = format!("{original_name} ({suffix})"); suffix += 1; }
        validate_folder_name(&name)?;
        let mut instance = create_instance(app.clone(), name, requested_version, "Vanilla".into(), String::new())?;
        instance.author_memory_mb = author_memory_mb;
        if let Some(value) = author_memory_mb { apply_author_memory(&mut instance, value); }
        let base = PathBuf::from(&instance.path);
        let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (modpack import)").build().map_err(|e| e.to_string())?;
        let result = if is_modrinth { import_modrinth_pack(&app, &client, &stage, &base).await }
            else { import_curseforge_pack(&app, &client, &stage, &base, &curseforge_key).await };
        match result {
            Ok((version, raw_loader)) => {
                if !version.is_empty() { instance.version = version; }
                let (loader, loader_version) = parse_imported_loader(&raw_loader);
                instance.loader = loader; instance.loader_version = loader_version; instance.source = format!("Importiert ({source_name})");
                fs::write(base.join("modhaven-instance.json"), serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                fs::write(base.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {} {}\nQuelle: Importiert ({})\n", instance.version, instance.loader, instance.loader_version, source_name)).map_err(|e| e.to_string())?;
                Ok(instance)
            }
            Err(error) => { let _ = fs::remove_dir_all(&base); Err(error) }
        }
    }.await;
    let _ = fs::remove_dir_all(&stage);
    imported
}

#[tauri::command]
async fn install_pack(app: tauri::AppHandle, pack: Pack, instance_name: String, curseforge_key: String, pack_version_id: String, pack_version_label: String) -> Result<InstanceInfo, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (modpack launcher)")).build().map_err(|e| e.to_string())?;
    emit_pack_progress(&app, "link", "", 0, 0);
    let url = pack_archive_url(&client, &pack, &curseforge_key, &pack_version_id).await?;
    let response = client.get(url).send().await.map_err(|e| format!("Pack-Download: {e}"))?;
    if pack.source == "CurseForge" && !response.status().is_success() { return Err(curseforge_download_error(response.status(), "dieses Modpack")); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let archive_total = response.content_length().unwrap_or(0);
    let mut archive: Vec<u8> = Vec::new();
    let mut response = response;
    let mut last_emit: Option<Instant> = None;
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("Pack-Download: {e}"))? {
        archive.extend_from_slice(&chunk);
        if last_emit.map_or(true, |t| t.elapsed().as_millis() >= 150) {
            last_emit = Some(Instant::now());
            emit_pack_progress(&app, "archive", "", archive.len() as u64, archive_total);
        }
    }
    emit_pack_progress(&app, "archive", "", archive.len() as u64, archive_total);
    let mut instance = create_instance(app.clone(), instance_name, pack.version.clone(), pack.loader.clone(), String::new())?;
    let base = PathBuf::from(&instance.path);
    let stage = base.join(".modhaven-import");
    let result = async {
        emit_pack_progress(&app, "extract", "", 0, 0);
        extract_zip(&archive, &stage)?;
        let manifest_memory = if stage.join("manifest.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("manifest.json")).map_err(|e| e.to_string())?).ok().and_then(|manifest| curseforge_manifest_memory_mb(&manifest))
        } else if stage.join("modrinth.index.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("modrinth.index.json")).map_err(|e| e.to_string())?).ok().and_then(|index| index.get("modhaven").and_then(|v| v.get("recommendedMemoryMb")).and_then(Value::as_u64).map(|v| v as u32).or_else(|| parse_author_memory_mb(&text(&index, "summary"))))
        } else { None };
        instance.author_memory_mb = manifest_memory.or(get_author_memory_recommendation(&client, &pack, &curseforge_key).await);
        if let Some(value) = instance.author_memory_mb { apply_author_memory(&mut instance, value); }
        let (version, loader) = if stage.join("modrinth.index.json").exists() {
            import_modrinth_pack(&app, &client, &stage, &base).await?
        } else {
            import_curseforge_pack(&app, &client, &stage, &base, &curseforge_key).await?
        };
        if !version.is_empty() { instance.version = version; }
        if !loader.is_empty() {
            let lower = loader.to_lowercase();
            let name = if lower.contains("neoforge") { "NeoForge" } else if lower.contains("fabric") { "Fabric" } else if lower.contains("quilt") { "Quilt" } else if lower.contains("forge") { "Forge" } else { "Modloader" };
            instance.loader_version = loader.split_whitespace().last().unwrap_or("").trim_start_matches("forge-").trim_start_matches("neoforge-").trim_start_matches("fabric-").trim_start_matches("quilt-").to_string();
            instance.loader = name.into();
        }
        instance.source = pack.source.clone();
        instance.project_id = pack.id.clone();
        instance.pack_version_id = pack_version_id.clone();
        instance.pack_version_label = pack_version_label.clone();
        if !pack.icon.starts_with("https://") { /* kein Icon vorhanden */ } else if let Ok(response) = client.get(&pack.icon).send().await {
            if response.status().is_success() {
                let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
                let lower = pack.icon.to_ascii_lowercase();
                let ext = if content_type.contains("jpeg") || content_type.contains("jpg") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if content_type.contains("webp") || lower.ends_with(".webp") { "webp" } else { "png" };
                if let Ok(bytes) = response.bytes().await {
                    if !bytes.is_empty() && bytes.len() <= 2 * 1024 * 1024 { store_instance_icon(&base, &mut instance, &bytes, ext); }
                }
            }
        }
        let metadata = serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?;
        fs::write(base.join("modhaven-instance.json"), metadata).map_err(|e| e.to_string())?;
        fs::write(base.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\nQuelle: {}\n", instance.version, instance.loader, instance.source)).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    }.await;
    let _ = fs::remove_dir_all(&stage);
    if let Err(error) = result { let _ = fs::remove_dir_all(&base); return Err(error); }
    Ok(instance)
}

async fn content_versions(client: &reqwest::Client, project: &Pack, version: &str, loader: &str, key: &str, kind: &str) -> Result<Vec<ContentRelease>,String> {
    let extension=if kind=="mod"{".jar"}else{".zip"};
    if project.source=="Modrinth" {
        let mut params=Vec::<(String,String)>::new();
        if !version.is_empty(){params.push(("game_versions".into(),serde_json::json!([version]).to_string()));}
        if kind=="mod"&&!loader.is_empty(){params.push(("loaders".into(),serde_json::json!([loader]).to_string()));}
        let data:Value=client.get(format!("https://api.modrinth.com/v2/project/{}/version",project.id)).query(&params).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
        return Ok(data.as_array().into_iter().flatten().filter_map(|v|{
            let files=v.get("files")?.as_array()?;
            let file=files.iter().find(|f|text(f,"filename").to_lowercase().ends_with(extension)&&f.get("primary").and_then(Value::as_bool)==Some(true)).or_else(||files.iter().find(|f|text(f,"filename").to_lowercase().ends_with(extension)))?;
            Some(ContentRelease{id:text(v,"id"),label:if text(v,"version_number").is_empty(){text(v,"name")}else{text(v,"version_number")},file_name:text(file,"filename")})
        }).collect());
    }
    if key.trim().is_empty(){return Err("Verbinde CurseForge, um Versionen abzurufen.".into());}
    let mut req=client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50",project.id)).header("x-api-key",key);
    if !version.is_empty(){req=req.query(&[("gameVersion",version)]);}
    let loader_id=match loader{"forge"=>Some("1"),"fabric"=>Some("4"),"quilt"=>Some("5"),"neoforge"=>Some("6"),_=>None};
    if kind=="mod" { if let Some(id)=loader_id {req=req.query(&[("modLoaderType",id)]);} }
    let data:Value=req.send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    Ok(data.get("data").and_then(Value::as_array).into_iter().flatten().filter(|f|text(f,"fileName").to_lowercase().ends_with(extension)).map(|f|ContentRelease{id:f.get("id").map(Value::to_string).unwrap_or_default(),label:if text(f,"displayName").is_empty(){text(f,"fileName")}else{text(f,"displayName")},file_name:text(f,"fileName")}).collect())
}

#[tauri::command]
async fn get_content_versions(project:Pack, version:String, loader:String, curseforge_key:String, kind:String)->Result<Vec<ContentRelease>,String>{
    if !["mod","resourcepack","shader"].contains(&kind.as_str()){return Err("Unbekannter Inhaltstyp.".into());}
    let client=reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e|e.to_string())?;
    content_versions(&client,&project,&version,&loader.to_lowercase(),&curseforge_key,&kind).await
}

#[tauri::command]
async fn get_project_icon(source:String,project_id:String,curseforge_key:String)->Result<String,String>{
    let client=reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e|e.to_string())?;
    let data:Value=if source=="Modrinth"{
        client.get(format!("https://api.modrinth.com/v2/project/{project_id}")).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    }else{
        if curseforge_key.trim().is_empty(){return Err("Für CurseForge-Icons wird ein API-Key benötigt.".into());}
        client.get(format!("https://api.curseforge.com/v1/mods/{project_id}")).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    };
    let icon=if source=="Modrinth"{text(&data,"icon_url")}else{text(data.get("data").unwrap_or(&Value::Null).get("logo").unwrap_or(&Value::Null),"url")};
    if icon.is_empty(){Err("Für diesen Eintrag gibt es kein Icon.".into())}else{Ok(icon)}
}

async fn modrinth_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
    let mut params = Vec::<(String, String)>::new();
    if !version.is_empty() { params.push(("game_versions".into(), serde_json::json!([version]).to_string())); }
    if !loader.is_empty() { params.push(("loaders".into(), serde_json::json!([loader]).to_string())); }
    let endpoint=if version_id.is_empty(){format!("https://api.modrinth.com/v2/project/{id}/version")}else{format!("https://api.modrinth.com/v2/project/{id}/version/{version_id}")};
    let versions: Value = client.get(endpoint).query(&params).send().await
        .map_err(|e| format!("Modrinth-Versionen: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let single=versions.is_object();
    let records = if single { vec![&versions] } else { versions.as_array().ok_or("Modrinth hat keine kompatible Version zurückgegeben.")?.iter().collect() };
    for record in records {
        if let Some(files) = record.get("files").and_then(Value::as_array) {
            let extension = if kind == "mod" { ".jar" } else { ".zip" };
            let file = files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(extension) && f.get("primary").and_then(Value::as_bool) == Some(true))
                .or_else(|| files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(extension)));
            if let Some(file) = file {
                let url = text(file, "url"); let name = text(file, "filename");
                if !url.is_empty() { return Ok((url, name, text(record,"id"))); }
            }
        }
    }
    Err("Für diese Version und diesen Loader wurde keine Mod-JAR gefunden.".into())
}

async fn curseforge_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, key: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
    if key.trim().is_empty() { return Err("Zum Hinzufügen von CurseForge-Mods zuerst einen API-Key verbinden.".into()); }
    let mut request = client.get(format!("https://api.curseforge.com/v1/mods/{id}/files?pageSize=50")).header("x-api-key", key);
    if !version.is_empty() { request = request.query(&[("gameVersion", version)]); }
    let loader_id = match loader { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
    if let Some(loader_id) = loader_id { request = request.query(&[("modLoaderType", loader_id)]); }
    let response: Value = request.send().await.map_err(|e| format!("CurseForge-Dateien: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let files = response.get("data").and_then(Value::as_array).ok_or("CurseForge hat keine Mod-Dateien zurückgegeben.")?;
    for file in files.iter().filter(|f|version_id.is_empty()||f.get("id").map(Value::to_string).as_deref()==Some(version_id)) {
        let name = text(file, "fileName");
        if !name.to_lowercase().ends_with(if kind == "mod" { ".jar" } else { ".zip" }) { continue; }
        check_curseforge_file_available(file, "diese CurseForge-Datei")?;
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let response = client.get(format!("https://api.curseforge.com/v1/mods/{id}/files/{file_id}/download-url")).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
            if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "diese CurseForge-Datei")); }
            let result: Value = response.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok((url, name, file.get("id").map(Value::to_string).unwrap_or_default())); }
    }
    Err("CurseForge stellt für diese Version keinen Download-Link bereit. Die Datei kann entfernt oder für Drittanbieter-Launcher gesperrt sein; Modhaven umgeht solche Sperren nicht.".into())
}

const SUGGESTED_MODS: &[&str] = &["fabric-api", "sodium", "lithium", "iris", "modmenu", "ferrite-core", "modernfix", "immediatelyfast", "entityculling", "embeddium", "jei", "emi", "mouse-tweaks", "appleskin", "jade", "xaeros-minimap", "xaeros-world-map"];

fn modrinth_project_pack(project: &Value, version: &str, loader: &str) -> Pack {
    let slug = text(project, "slug");
    Pack {
        source: "Modrinth".into(),
        id: text(project, "id"),
        slug: slug.clone(),
        title: text(project, "title"),
        description: text(project, "description"),
        icon: text(project, "icon_url"),
        url: format!("https://modrinth.com/mod/{slug}"),
        downloads: number(project, "downloads"),
        version: version.into(),
        loader: loader.into(),
        score: number(project, "followers"),
    }
}

fn curseforge_mod_pack(item: &Value) -> Pack {
    let logo = item.get("logo").unwrap_or(&Value::Null);
    let slug = text(item, "slug");
    let site = item.get("links").map(|l| text(l, "websiteUrl")).unwrap_or_default();
    Pack {
        source: "CurseForge".into(),
        id: item.get("id").map(Value::to_string).unwrap_or_default(),
        slug: slug.clone(),
        title: text(item, "name"),
        description: text(item, "summary"),
        icon: text(logo, "url"),
        url: if site.is_empty() { format!("https://www.curseforge.com/minecraft/mc-mods/{slug}") } else { site },
        downloads: number(item, "downloadCount"),
        version: String::new(),
        loader: String::new(),
        score: number(item, "downloadCount"),
    }
}

/// Bekannte, nützliche Mods, die zu Minecraft-Version und Loader der Instanz passen.
#[tauri::command]
async fn suggest_mods(version: String, loader: String) -> Result<Vec<Pack>, String> {
    let loader = loader.to_lowercase();
    if !matches!(loader.as_str(), "fabric" | "quilt" | "forge" | "neoforge") { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (suggestions)").timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let ids = serde_json::json!(SUGGESTED_MODS).to_string();
    let projects: Value = client.get("https://api.modrinth.com/v2/projects").query(&[("ids", ids)]).send().await
        .map_err(|e| format!("Modrinth: {e}"))?.error_for_status().map_err(|e| format!("Modrinth: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let projects: Vec<Value> = projects.as_array().cloned().unwrap_or_default();
    let checks = projects.iter().map(|project| {
        let client = client.clone();
        let id = text(project, "id");
        let params = vec![("game_versions", serde_json::json!([version]).to_string()), ("loaders", serde_json::json!([loader]).to_string())];
        async move {
            match client.get(format!("https://api.modrinth.com/v2/project/{id}/version")).query(&params).send().await {
                Ok(response) if response.status().is_success() => response.json::<Value>().await.ok().and_then(|v| v.as_array().map(|a| !a.is_empty())).unwrap_or(false),
                _ => false,
            }
        }
    }).collect::<Vec<_>>();
    let fits = futures_util::future::join_all(checks).await;
    let mut result: Vec<(usize, Pack)> = projects.iter().zip(fits).filter(|(_, ok)| *ok)
        .map(|(project, _)| (SUGGESTED_MODS.iter().position(|slug| *slug == text(project, "slug")).unwrap_or(usize::MAX), modrinth_project_pack(project, &version, &loader)))
        .collect();
    result.sort_by_key(|(index, _)| *index);
    Ok(result.into_iter().map(|(_, pack)| pack).collect())
}

/// Pflicht-Abhängigkeiten der Mod-Version, die für diese Instanz installiert würde.
#[tauri::command]
async fn get_required_dependencies(source: String, project_id: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (dependencies)").timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let loader = loader.to_lowercase();
    let mut result = Vec::<Pack>::new();
    if source == "Modrinth" {
        let mut params = Vec::<(String, String)>::new();
        if !version.is_empty() { params.push(("game_versions".into(), serde_json::json!([version]).to_string())); }
        if !loader.is_empty() { params.push(("loaders".into(), serde_json::json!([loader]).to_string())); }
        let versions: Value = client.get(format!("https://api.modrinth.com/v2/project/{project_id}/version")).query(&params).send().await
            .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let record = versions.as_array().and_then(|list| list.iter().find(|r| r.get("files").and_then(Value::as_array).map(|files| files.iter().any(|f| text(f, "filename").to_lowercase().ends_with(".jar"))).unwrap_or(false)));
        let Some(record) = record else { return Ok(result); };
        let mut seen = HashSet::<String>::new();
        for dependency in record.get("dependencies").and_then(Value::as_array).into_iter().flatten() {
            if text(dependency, "dependency_type") != "required" { continue; }
            let id = text(dependency, "project_id");
            if id.is_empty() || id == project_id || !seen.insert(id.clone()) { continue; }
            let Ok(response) = client.get(format!("https://api.modrinth.com/v2/project/{id}")).send().await else { continue; };
            if !response.status().is_success() { continue; }
            if let Ok(project) = response.json::<Value>().await { result.push(modrinth_project_pack(&project, &version, &loader)); }
        }
    } else if source == "CurseForge" {
        if curseforge_key.trim().is_empty() { return Ok(result); }
        let mut request = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files?pageSize=50")).header("x-api-key", curseforge_key.trim());
        if !version.is_empty() { request = request.query(&[("gameVersion", version.as_str())]); }
        let loader_id = match loader.as_str() { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
        if let Some(loader_id) = loader_id { request = request.query(&[("modLoaderType", loader_id)]); }
        let response: Value = request.send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let file = response.get("data").and_then(Value::as_array).and_then(|files| files.iter().find(|f| text(f, "fileName").to_lowercase().ends_with(".jar")));
        let Some(file) = file else { return Ok(result); };
        let mut seen = HashSet::<String>::new();
        for dependency in file.get("dependencies").and_then(Value::as_array).into_iter().flatten() {
            if dependency.get("relationType").and_then(Value::as_u64) != Some(3) { continue; }
            let id = dependency.get("modId").map(Value::to_string).unwrap_or_default();
            if id.is_empty() || id == project_id || !seen.insert(id.clone()) { continue; }
            let Ok(response) = client.get(format!("https://api.curseforge.com/v1/mods/{id}")).header("x-api-key", curseforge_key.trim()).send().await else { continue; };
            if !response.status().is_success() { continue; }
            if let Ok(body) = response.json::<Value>().await {
                if let Some(item) = body.get("data") { result.push(curseforge_mod_pack(item)); }
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ModCompat { game_version: String, loaders: Vec<String> }

fn release_version_key(version: &str) -> Option<Vec<u32>> {
    let parts: Vec<&str> = version.split('.').collect();
    if !(parts.len() == 2 || parts.len() == 3) { return None; }
    parts.iter().map(|p| p.parse::<u32>().ok()).collect()
}

/// Welche Minecraft-Versionen und Loader unterstützt eine Mod?
#[tauri::command]
async fn get_mod_compatibility(project: Pack, curseforge_key: String) -> Result<Vec<ModCompat>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (compatibility)").timeout(std::time::Duration::from_secs(25)).build().map_err(|e| e.to_string())?;
    let mut table = BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    let wanted = ["fabric", "quilt", "forge", "neoforge"];
    if project.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", project.id)).send().await
            .map_err(|e| format!("Modrinth: {e}"))?.error_for_status().map_err(|e| format!("Modrinth: {e}"))?.json().await.map_err(|e| e.to_string())?;
        for record in data.as_array().into_iter().flatten() {
            let has_jar = record.get("files").and_then(Value::as_array).map(|files| files.iter().any(|f| text(f, "filename").to_lowercase().ends_with(".jar"))).unwrap_or(false);
            if !has_jar { continue; }
            let loaders: Vec<String> = record.get("loaders").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|l| wanted.contains(l)).map(str::to_string).collect();
            if loaders.is_empty() { continue; }
            for game in record.get("game_versions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                if release_version_key(game).is_none() { continue; }
                table.entry(game.to_string()).or_default().extend(loaders.iter().cloned());
            }
        }
    } else {
        if curseforge_key.trim().is_empty() { return Err("Verbinde CurseForge, um die Versionen dieser Mod abzurufen.".into()); }
        let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}", project.id)).header("x-api-key", curseforge_key.trim()).send().await
            .map_err(|e| format!("CurseForge: {e}"))?.error_for_status().map_err(|e| format!("CurseForge: {e}"))?.json().await.map_err(|e| e.to_string())?;
        for index in data.get("data").and_then(|d| d.get("latestFilesIndexes")).and_then(Value::as_array).into_iter().flatten() {
            let game = text(index, "gameVersion");
            if release_version_key(&game).is_none() { continue; }
            let loader = match index.get("modLoader").and_then(Value::as_u64) { Some(1) => "forge", Some(4) => "fabric", Some(5) => "quilt", Some(6) => "neoforge", _ => continue };
            table.entry(game).or_default().insert(loader.to_string());
        }
    }
    let mut result: Vec<ModCompat> = table.into_iter().map(|(game_version, loaders)| ModCompat { game_version, loaders: loaders.into_iter().collect() }).collect();
    result.sort_by(|a, b| release_version_key(&b.game_version).cmp(&release_version_key(&a.game_version)));
    if result.is_empty() { return Err("Für diese Mod wurden keine unterstützten Versionen gefunden.".into()); }
    Ok(result)
}

#[tauri::command]
async fn install_mod(app: tauri::AppHandle, instance_id: String, mod_project: Pack, version: String, loader: String, curseforge_key: String, kind: String, file_version_id: String, version_label: String, replace_file: String) -> Result<InstalledMod, String> {
    if instance_id.trim().is_empty() { return Err("Ungültige Instanz.".into()); }
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let instance_root = &base;
    if !instance_root.is_dir() { return Err("Instanzordner wurde nicht gefunden. Öffne die Instanz erneut.".into()); }
    fs::create_dir_all(&root).map_err(|e| format!("Zielordner konnte nicht erstellt werden: {e}"))?;
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (mod manager)")).build().map_err(|e| e.to_string())?;
    let (url, original_name, resolved_version_id) = if mod_project.source == "Modrinth" {
        modrinth_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &kind, &file_version_id).await?
    } else {
        curseforge_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &curseforge_key, &kind, &file_version_id).await?
    };
    let response = client.get(&url).send().await.map_err(|e| format!("Mod-Download: {e}"))?;
    if mod_project.source == "CurseForge" && !response.status().is_success() { return Err(curseforge_download_error(response.status(), "diese Mod")); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let extension = if kind == "mod" { ".jar" } else { ".zip" };
    let leaf = Path::new(&original_name).file_name().and_then(|s| s.to_str()).unwrap_or("content.zip");
    let mut file_name = leaf.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')') { c } else { '_' }).collect::<String>();
    if !file_name.to_lowercase().ends_with(extension) { file_name.push_str(extension); }
    let path = root.join(&file_name);
    let old_name=replace_file.chars().map(|c|if c.is_ascii_alphanumeric()||matches!(c,'.'|'-'|'_'|'('|')'){c}else{'_'}).collect::<String>();
    let old_path=if old_name.is_empty(){None}else{Some(root.join(&old_name))};
    if let Some(old)=&old_path { if !old.is_file(){return Err("Die bisherige Datei wurde nicht gefunden.".into());} }
    if path.exists() && old_path.as_ref()!=Some(&path) { return Err("Eine Datei mit diesem Namen liegt bereits in der Instanz.".into()); }
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let temp=root.join(format!(".modhaven-{stamp}.tmp"));
    let backup=root.join(format!(".modhaven-{stamp}.bak"));
    fs::write(&temp,bytes).map_err(|e|format!("Datei konnte nicht gespeichert werden: {e}"))?;
    if let Some(old)=&old_path { if let Err(e)=fs::rename(old,&backup){let _=fs::remove_file(&temp);return Err(e.to_string());} }
    if let Err(e)=fs::rename(&temp,&path){if old_path.is_some(){let _=fs::rename(&backup,old_path.as_ref().unwrap());}let _=fs::remove_file(&temp);return Err(e.to_string());}
    let installed = InstalledMod { kind:kind.clone(), source: mod_project.source, id: mod_project.id, title: mod_project.title, file_name:file_name.clone(), url: mod_project.url, version_id:resolved_version_id, version_label:if version_label.trim().is_empty(){"Aktuelle Version".into()}else{version_label}, icon:mod_project.icon, enabled:true };
    {
        let manifest_path = base.join("modhaven-instance.json");
        if manifest_path.exists() {
            let update = (|| -> Result<(), String> {
                let data = fs::read(&manifest_path).map_err(|e| e.to_string())?;
                let mut info: InstanceInfo = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
                info.mods.retain(|item|!(item.file_name==old_name && item.kind==kind));
                info.mods.push(installed.clone());
                fs::write(&manifest_path, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })();
            if let Err(error) = update { let _ = fs::remove_file(&path); if old_path.is_some(){let _=fs::rename(&backup,old_path.as_ref().unwrap());} return Err(error); }
        }
    }
    if old_path.is_some(){let _=fs::remove_file(backup);}
    Ok(installed)
}

/// Lädt das Icon eines installierten Modpacks nach (für Instanzen ohne Icon).
#[tauri::command]
async fn fetch_pack_icon(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<InstanceInfo>, String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if !info.icon.is_empty() || info.project_id.is_empty() { return Ok(None); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (pack icon)").timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let url = if info.source == "Modrinth" {
        let v: Value = client.get(format!("https://api.modrinth.com/v2/project/{}", info.project_id)).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        text(&v, "icon_url")
    } else if info.source == "CurseForge" && !curseforge_key.trim().is_empty() {
        let v: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}", info.project_id)).header("x-api-key", curseforge_key.trim()).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        text(v.get("data").and_then(|d| d.get("logo")).unwrap_or(&Value::Null), "thumbnailUrl")
    } else { return Ok(None); };
    if !url.starts_with("https://") { return Ok(None); }
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Ok(None); }
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let lower = url.to_ascii_lowercase();
    let ext = if content_type.contains("jpeg") || content_type.contains("jpg") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if content_type.contains("webp") || lower.ends_with(".webp") { "webp" } else { "png" };
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 { return Ok(None); }
    store_instance_icon(&base, &mut info, &bytes, ext);
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(Some(info))
}

/// CurseForge-Fingerabdruck (MurmurHash2, Seed 1, ohne Leerraum-Bytes).
fn cf_fingerprint(data: &[u8]) -> u32 {
    let filtered: Vec<u8> = data.iter().copied().filter(|b| !matches!(b, 9 | 10 | 13 | 32)).collect();
    let m: u32 = 0x5bd1_e995;
    let mut h: u32 = 1 ^ (filtered.len() as u32);
    let mut chunks = filtered.chunks_exact(4);
    for c in &mut chunks {
        let mut k = u32::from_le_bytes([c[0], c[1], c[2], c[3]]);
        k = k.wrapping_mul(m);
        k ^= k >> 24;
        k = k.wrapping_mul(m);
        h = h.wrapping_mul(m);
        h ^= k;
    }
    let rem = chunks.remainder();
    match rem.len() {
        3 => { h ^= (rem[2] as u32) << 16; h ^= (rem[1] as u32) << 8; h ^= rem[0] as u32; h = h.wrapping_mul(m); }
        2 => { h ^= (rem[1] as u32) << 8; h ^= rem[0] as u32; h = h.wrapping_mul(m); }
        1 => { h ^= rem[0] as u32; h = h.wrapping_mul(m); }
        _ => {}
    }
    h ^= h >> 13;
    h = h.wrapping_mul(m);
    h ^= h >> 15;
    h
}

fn jar_fingerprint_cached(path: &Path) -> Option<u32> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<(PathBuf, u64), u32>>> = OnceLock::new();
    let meta = path.metadata().ok()?;
    if meta.len() == 0 || meta.len() > 150 * 1024 * 1024 { return None; }
    let key = (path.to_path_buf(), meta.len());
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).copied()) { return Some(found); }
    let value = cf_fingerprint(&fs::read(path).ok()?);
    if let Ok(mut c) = cache.lock() { c.insert(key, value); }
    Some(value)
}

fn is_numeric_mod_name(name: &str) -> bool {
    let stem = name.trim_end_matches(".jar");
    let mut parts = stem.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), None) => !a.is_empty() && !b.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// Erkennt Mods einer Instanz anhand ihres Inhalts (Modrinth: SHA-1, CurseForge: Fingerabdruck).
#[tauri::command]
async fn identify_instance_mods(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<usize, String> {
    use std::collections::{HashMap, HashSet};
    let base = instance_path(&app, &instance_id)?;
    let root = base.join(".minecraft").join("mods");
    let manifest = base.join("modhaven-instance.json");
    let info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let known: HashSet<String> = info.mods.iter().filter(|m| m.kind == "mod" && m.source != "Lokale Datei").map(|m| m.file_name.clone()).collect();
    let scan_root = root.clone();
    let files: Vec<(String, bool, String, u32)> = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&scan_root) else { return out; };
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
            let disk = entry.file_name().to_string_lossy().to_string();
            let disabled = disk.to_ascii_lowercase().ends_with(".jar.disabled");
            let canonical = if disabled { disk[..disk.len() - 9].to_string() } else { disk.clone() };
            if !canonical.to_ascii_lowercase().ends_with(".jar") || known.contains(&canonical) { continue; }
            let sha1 = mc_launcher_core::io::hash::sha1_file(entry.path()).unwrap_or_default();
            let fingerprint = fs::read(entry.path()).map(|b| cf_fingerprint(&b)).unwrap_or(0);
            out.push((canonical, disabled, sha1, fingerprint));
        }
        out
    }).await.map_err(|e| e.to_string())?;
    if files.is_empty() { return Ok(0); }

    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (mod identification)").build().map_err(|e| e.to_string())?;
    let mut found: Vec<InstalledMod> = Vec::new();
    let mut matched: HashSet<String> = HashSet::new();

    // CurseForge: Dateien, die nur ProjektID-DateiID heißen (ältere Installationen)
    let early_key = curseforge_key.trim().to_string();
    if !early_key.is_empty() {
        let numeric: Vec<(&(String, bool, String, u32), u64, u64)> = files.iter().filter(|f| is_numeric_mod_name(&f.0)).filter_map(|f| {
            let (a, b) = f.0.trim_end_matches(".jar").split_once('-')?;
            Some((f, a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
        }).collect();
        if !numeric.is_empty() {
            let mut file_map: HashMap<u64, Value> = HashMap::new();
            let file_ids: Vec<u64> = numeric.iter().map(|n| n.2).collect();
            for chunk in file_ids.chunks(100) {
                if let Ok(r) = client.post("https://api.curseforge.com/v1/mods/files").header("x-api-key", &early_key).json(&serde_json::json!({ "fileIds": chunk })).send().await {
                    if let Ok(v) = r.json::<Value>().await {
                        for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                            if let Some(id) = item.get("id").and_then(Value::as_u64) { file_map.insert(id, item); }
                        }
                    }
                }
            }
            let mut mod_map: HashMap<u64, Value> = HashMap::new();
            let project_ids: Vec<u64> = numeric.iter().map(|n| n.1).collect::<HashSet<_>>().into_iter().collect();
            for chunk in project_ids.chunks(100) {
                if let Ok(r) = client.post("https://api.curseforge.com/v1/mods").header("x-api-key", &early_key).json(&serde_json::json!({ "modIds": chunk })).send().await {
                    if let Ok(v) = r.json::<Value>().await {
                        for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                            if let Some(id) = item.get("id").and_then(Value::as_u64) { mod_map.insert(id, item); }
                        }
                    }
                }
            }
            for (f, project_id, file_id) in numeric {
                let Some(file) = file_map.get(&file_id) else { continue; };
                let real_name = text(file, "fileName");
                let mut final_name = f.0.clone();
                if real_name.to_ascii_lowercase().ends_with(".jar") && !real_name.contains(['/', '\\']) {
                    let suffix = if f.1 { ".disabled" } else { "" };
                    let target = root.join(format!("{real_name}{suffix}"));
                    if !target.exists() && fs::rename(root.join(format!("{}{suffix}", f.0)), &target).is_ok() { final_name = real_name.clone(); }
                }
                let data = mod_map.get(&project_id).cloned().unwrap_or(Value::Null);
                let title = text(&data, "name");
                found.push(InstalledMod {
                    kind: "mod".into(), source: "CurseForge".into(), id: project_id.to_string(),
                    title: if title.is_empty() { final_name.trim_end_matches(".jar").to_string() } else { title },
                    file_name: final_name,
                    url: text(data.get("links").unwrap_or(&Value::Null), "websiteUrl"),
                    version_id: file_id.to_string(), version_label: real_name,
                    icon: text(data.get("logo").unwrap_or(&Value::Null), "thumbnailUrl"), enabled: !f.1,
                });
                matched.insert(f.0.clone());
            }
        }
    }

    // Modrinth
    let hashes: Vec<&str> = files.iter().filter(|f| !f.2.is_empty()).map(|f| f.2.as_str()).collect();
    if let Ok(resp) = client.post("https://api.modrinth.com/v2/version_files").json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })).send().await {
        if let Ok(map) = resp.json::<Value>().await {
            if let Some(obj) = map.as_object() {
                let ids: Vec<String> = obj.values().map(|v| text(v, "project_id")).filter(|s| !s.is_empty()).collect::<HashSet<_>>().into_iter().collect();
                let mut projects: HashMap<String, Value> = HashMap::new();
                if !ids.is_empty() {
                    if let Ok(r) = client.get("https://api.modrinth.com/v2/projects").query(&[("ids", serde_json::to_string(&ids).unwrap_or_default())]).send().await {
                        if let Ok(Value::Array(list)) = r.json::<Value>().await { for p in list { projects.insert(text(&p, "id"), p); } }
                    }
                }
                for (canonical, disabled, sha1, _) in &files {
                    let Some(version) = obj.get(sha1) else { continue; };
                    let project_id = text(version, "project_id");
                    let project = projects.get(&project_id).cloned().unwrap_or(Value::Null);
                    let title = text(&project, "title");
                    let slug = text(&project, "slug");
                    found.push(InstalledMod {
                        kind: "mod".into(), source: "Modrinth".into(), id: project_id,
                        title: if title.is_empty() { canonical.trim_end_matches(".jar").to_string() } else { title },
                        file_name: canonical.clone(),
                        url: if slug.is_empty() { String::new() } else { format!("https://modrinth.com/mod/{slug}") },
                        version_id: text(version, "id"), version_label: text(version, "version_number"),
                        icon: text(&project, "icon_url"), enabled: !*disabled,
                    });
                    matched.insert(canonical.clone());
                }
            }
        }
    }

    // CurseForge (Fingerabdruck)
    let key = curseforge_key.trim().to_string();
    let rest: Vec<&(String, bool, String, u32)> = files.iter().filter(|f| !matched.contains(&f.0)).collect();
    if !key.is_empty() && !rest.is_empty() {
        let fingerprints: Vec<u32> = rest.iter().map(|f| f.3).collect();
        if let Ok(resp) = client.post("https://api.curseforge.com/v1/fingerprints/432").header("x-api-key", &key).json(&serde_json::json!({ "fingerprints": fingerprints })).send().await {
            if let Ok(value) = resp.json::<Value>().await {
                let matches = value.get("data").and_then(|d| d.get("exactMatches")).and_then(Value::as_array).cloned().unwrap_or_default();
                let mut by_fingerprint: HashMap<u64, (u64, Value)> = HashMap::new();
                for m in &matches {
                    let file = m.get("file").cloned().unwrap_or(Value::Null);
                    if let (Some(fp), Some(mod_id)) = (file.get("fileFingerprint").and_then(Value::as_u64), m.get("id").and_then(Value::as_u64)) { by_fingerprint.insert(fp, (mod_id, file)); }
                }
                let mod_ids: Vec<u64> = by_fingerprint.values().map(|(id, _)| *id).collect::<HashSet<_>>().into_iter().collect();
                let mut mods: HashMap<u64, Value> = HashMap::new();
                if !mod_ids.is_empty() {
                    if let Ok(r) = client.post("https://api.curseforge.com/v1/mods").header("x-api-key", &key).json(&serde_json::json!({ "modIds": mod_ids })).send().await {
                        if let Ok(v) = r.json::<Value>().await {
                            for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                                if let Some(id) = item.get("id").and_then(Value::as_u64) { mods.insert(id, item); }
                            }
                        }
                    }
                }
                for (canonical, disabled, _, fingerprint) in rest {
                    let Some((mod_id, file)) = by_fingerprint.get(&(*fingerprint as u64)) else { continue; };
                    let real_name = text(file, "fileName");
                    let mut final_name = canonical.clone();
                    if is_numeric_mod_name(canonical) && real_name.to_ascii_lowercase().ends_with(".jar") && !real_name.contains(['/', '\\']) {
                        let suffix = if *disabled { ".disabled" } else { "" };
                        let target = root.join(format!("{real_name}{suffix}"));
                        if !target.exists() && fs::rename(root.join(format!("{canonical}{suffix}")), &target).is_ok() { final_name = real_name.clone(); }
                    }
                    let data = mods.get(mod_id).cloned().unwrap_or(Value::Null);
                    let title = text(&data, "name");
                    found.push(InstalledMod {
                        kind: "mod".into(), source: "CurseForge".into(), id: mod_id.to_string(),
                        title: if title.is_empty() { final_name.trim_end_matches(".jar").to_string() } else { title },
                        file_name: final_name,
                        url: text(data.get("links").unwrap_or(&Value::Null), "websiteUrl"),
                        version_id: file.get("id").and_then(Value::as_u64).map(|v| v.to_string()).unwrap_or_default(),
                        version_label: real_name,
                        icon: text(data.get("logo").unwrap_or(&Value::Null), "thumbnailUrl"), enabled: !*disabled,
                    });
                }
            }
        }
    }

    if found.is_empty() { return Ok(0); }
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let names: HashSet<String> = found.iter().map(|m| m.file_name.clone()).collect();
    let old_numeric: HashSet<String> = files.iter().map(|f| f.0.clone()).collect();
    info.mods.retain(|m| !(m.kind == "mod" && (names.contains(&m.file_name) || old_numeric.contains(&m.file_name) && m.source == "Lokale Datei")));
    let count = found.len();
    info.mods.extend(found);
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(count)
}

#[tauri::command]
async fn list_instance_mods(app: tauri::AppHandle, instance_id: String) -> Result<Vec<InstalledMod>, String> {
    tauri::async_runtime::spawn_blocking(move || list_instance_mods_blocking(app, instance_id)).await.map_err(|e| e.to_string())?
}

fn list_instance_mods_blocking(app: tauri::AppHandle, instance_id: String) -> Result<Vec<InstalledMod>, String> {
    let base = instance_path(&app, &instance_id)?;
    let root = base.join(".minecraft").join("mods");
    fs::create_dir_all(&root).map_err(|e| e.to_string())?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let mut items = Vec::new();
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
        let disk_name = entry.file_name().to_string_lossy().to_string();
        let enabled = !disk_name.to_ascii_lowercase().ends_with(".jar.disabled");
        let canonical_name = if enabled { disk_name.clone() } else { disk_name[..disk_name.len()-9].to_string() };
        if !canonical_name.to_ascii_lowercase().ends_with(".jar") { continue; }
        if let Some(mut item) = info.mods.iter().find(|m| m.kind == "mod" && m.file_name == canonical_name).cloned() {
            item.enabled = enabled;
            items.push(item);
        } else {
            let title = canonical_name.trim_end_matches(".jar").to_string();
            items.push(InstalledMod { kind:"mod".into(), source:"Lokale Datei".into(), id:String::new(), title, file_name:canonical_name, url:String::new(), version_id:String::new(), version_label:"Lokale Mod".into(), icon:String::new(), enabled });
        }
    }
    info.mods.retain(|m| m.kind != "mod" || items.iter().any(|entry| entry.file_name == m.file_name));
    for item in &items {
        if let Some(existing) = info.mods.iter_mut().find(|m| m.kind == "mod" && m.file_name == item.file_name) { existing.enabled = item.enabled; }
        else { info.mods.push(item.clone()); }
    }
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(items)
}

#[tauri::command]
fn set_mod_enabled(app: tauri::AppHandle, instance_id: String, file_name: String, enabled: bool) -> Result<(), String> {
    let base = instance_path(&app, &instance_id)?;
    let root = base.join(".minecraft").join("mods");
    let safe_name = file_name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')') { c } else { '_' }).collect::<String>();
    if !safe_name.to_ascii_lowercase().ends_with(".jar") { return Err("Nur JAR-Mods können ein- oder ausgeschaltet werden.".into()); }
    let active = root.join(&safe_name);
    let disabled = root.join(format!("{safe_name}.disabled"));
    if enabled {
        if !active.exists() && disabled.exists() { fs::rename(&disabled, &active).map_err(|e| format!("Mod konnte nicht aktiviert werden: {e}"))?; }
        else if !active.exists() { return Err("Die Mod-Datei wurde nicht gefunden.".into()); }
    } else {
        if active.exists() && !disabled.exists() { fs::rename(&active, &disabled).map_err(|e| format!("Mod konnte nicht deaktiviert werden: {e}"))?; }
        else if !disabled.exists() { return Err("Die Mod-Datei wurde nicht gefunden.".into()); }
    }
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Some(item) = info.mods.iter_mut().find(|m| m.kind == "mod" && m.file_name == safe_name) { item.enabled = enabled; }
    else {
        info.mods.push(InstalledMod { kind:"mod".into(), source:"Lokale Datei".into(), id:String::new(), title:safe_name.trim_end_matches(".jar").to_string(), file_name:safe_name, url:String::new(), version_id:String::new(), version_label:"Lokale Mod".into(), icon:String::new(), enabled });
    }
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
fn remove_mod(app: tauri::AppHandle, instance_id: String, file_name: String, kind: String) -> Result<(), String> {
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let safe_name = file_name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')') { c } else { '_' }).collect::<String>();
    let path = root.join(&safe_name);
    let disabled_path = root.join(format!("{safe_name}.disabled"));
    if path.exists() { fs::remove_file(path).map_err(|e| e.to_string())?; }
    if disabled_path.exists() { fs::remove_file(disabled_path).map_err(|e| e.to_string())?; }
    {
        let manifest_path = base.join("modhaven-instance.json");
        if manifest_path.exists() {
            let data = fs::read(&manifest_path).map_err(|e| e.to_string())?;
            let mut info: InstanceInfo = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
            info.mods.retain(|item| item.file_name != file_name);
            fs::write(&manifest_path, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

// Im Debug-Build ist Single-Instance aus; so bleibt die Abhängigkeit trotzdem "benutzt" (keine Cargo-Warnung).
#[cfg(debug_assertions)]
use tauri_plugin_single_instance as _;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // WebKitGTK: Der DMABUF-Zeichenweg verursacht in VMs und mit manchen Treibern Streifen oder ein leeres Fenster
    // (Ubuntu/GNOME, Linux Mint/X11). Wer die Variable selbst setzt, behält seinen Wert.
    #[cfg(target_os = "linux")]
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none() {
        // SAFETY: ganz am Anfang aufgerufen, bevor Threads gestartet werden.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1"); }
    }
    let cli = parse_cli(&std::env::args().skip(1).collect::<Vec<_>>());
    if cli.help { print_console(cli_help()); std::process::exit(0); }
    if cli.version { print_console(&format!("Modhaven {}\n", env!("CARGO_PKG_VERSION"))); std::process::exit(0); }
    if let Some(error) = &cli.error { print_console(&format!("{error}\n\n{}", cli_help())); std::process::exit(2); }
    let isolated = cli.dir.is_some();
    if let Some(dir) = &cli.dir {
        let mut path = PathBuf::from(dir);
        if path.is_relative() { if let Ok(current) = std::env::current_dir() { path = current.join(path); } }
        let _ = fs::create_dir_all(&path);
        let _ = CLI_DIR.set(path);
    }
    if std::env::var_os("MODHAVEN_RESTART").is_some() {
        // Neustart nach hängender Oberfläche: kurz warten, bis der alte Prozess beendet ist.
        std::thread::sleep(std::time::Duration::from_secs(2));
    }
    if let Some(dir) = portable_dir() {
        let webview = dir.join("webview");
        let _ = fs::create_dir_all(&webview);
        unsafe { std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &webview); }
    }
    let builder = tauri::Builder::default();
    // Nur im Release-Build: Neustarts im Entwicklungsmodus sollen nicht an einen alten, versteckten Prozess gehen.
    #[cfg(not(debug_assertions))]
    let builder = if isolated { builder } else {
        builder.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            let forwarded = parse_cli(&args.iter().skip(1).cloned().collect::<Vec<_>>());
            if !quiet_launch(app, &forwarded) { show_main_window(app); }
            queue_cli(app, forwarded, Some(cwd.as_str()));
        }))
    };
    #[cfg(debug_assertions)]
    let _ = isolated;
    builder
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started | tauri::webview::PageLoadEvent::Finished) {
                let host = payload.url().host_str().unwrap_or_default();
                let is_provider = host == "modrinth.com" || host.ends_with(".modrinth.com") || host == "curseforge.com" || host.ends_with(".curseforge.com");
                if is_provider {
                    let _ = webview.eval(r#"(() => {
                      if (window.top !== window.self) return;
                      const install = () => {
                        if (!document.documentElement) return;
                        if (document.getElementById('modhaven-return-bar')) return;
                        const bar = document.createElement('div'); bar.id = 'modhaven-return-bar';
                        bar.style.cssText = 'position:fixed;z-index:2147483647;top:0;left:0;right:0;height:48px;display:flex;align-items:center;padding:0 18px;background:#151b17;color:#eef4ed;border-bottom:1px solid #405143;font:600 13px Segoe UI,Arial,sans-serif;box-shadow:0 3px 14px #0008;box-sizing:border-box';
                        const button = document.createElement('button'); button.textContent = '←  Zurück zu Modhaven';
                        button.style.cssText = 'height:32px;padding:0 12px;border:1px solid #536a4e;border-radius:6px;background:#a8e88b;color:#172018;font:700 12px Segoe UI,Arial,sans-serif;cursor:pointer';
                        button.onclick = () => { if (history.length > 1) history.back(); else location.href = navigator.userAgent.includes('Windows') ? 'http://tauri.localhost/' : 'tauri://localhost/'; };
                        const label = document.createElement('span'); label.textContent = 'Modpack-Seite'; label.style.cssText = 'margin-left:14px;color:#aab7ac;font-size:11px';
                        bar.append(button,label); document.documentElement.appendChild(bar); document.documentElement.style.scrollPaddingTop = '52px'; if (document.body) document.body.style.paddingTop = '48px';
                      };
                      document.addEventListener('DOMContentLoaded', install, {once:true});
                      install();
                    })();"#);
                }
            }
        })
        .plugin(tauri_plugin_deep_link::init())
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if CLOSE_TO_TRAY.load(std::sync::atomic::Ordering::Relaxed) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(move |app| {
            let quiet = quiet_launch(app.handle(), &cli);
            queue_cli(app.handle(), cli, None);
            if !quiet { show_main_window(app.handle()); }
            let handle = app.handle().clone();
            std::thread::spawn(move || {
                // Token beim Start im Hintergrund erneuern (nur im RAM halten).
                if auth_entry().ok().and_then(|e| e.get_password().ok()).is_some() {
                    let _ = obtain_login(&handle, None);
                }
            });
            {
                let ready_app = app.handle().clone();
                match tauri::webview_version() {
                    Ok(version) => log_info(&ready_app, format!("WebView2-Version: {version}")),
                    Err(error) => log_info(&ready_app, format!("WebView2 nicht gefunden oder nicht nutzbar: {error}")),
                }
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    if FRONTEND_READY.load(std::sync::atomic::Ordering::Relaxed) { return; }
                    log_info(&ready_app, "Die Oberfläche hat sich nach 10 Sekunden nicht gemeldet – sie wird neu geladen.");
                    if let Some(window) = ready_app.get_webview_window("main") { let _ = window.eval("window.location.reload()"); }
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    if FRONTEND_READY.load(std::sync::atomic::Ordering::Relaxed) { return; }
                    if std::env::var_os("MODHAVEN_RESTART").is_some() {
                        log_info(&ready_app, "Die Oberfläche startet auch nach einem Neustart nicht (WebView2 prüfen).");
                        return;
                    }
                    log_info(&ready_app, "Die Oberfläche reagiert nicht – Modhaven startet sich einmal neu.");
                    if let Ok(exe) = std::env::current_exe() {
                        let spawned = std::process::Command::new(exe)
                            .args(std::env::args_os().skip(1))
                            .env("MODHAVEN_RESTART", "1")
                            .spawn();
                        if spawned.is_ok() { ready_app.exit(0); }
                    }
                });
            }
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                let link_handle = app.handle().clone();
                app.deep_link().on_open_url(move |event| {
                    for url in event.urls() { handle_curseforge_link(&link_handle, url.as_str()); }
                });
                #[cfg(any(windows, target_os = "linux"))]
                { let _ = app.deep_link().register_all(); }
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    for url in urls { handle_curseforge_link(app.handle(), url.as_str()); }
                }
            }
            let show = tauri::menu::MenuItem::with_id(app, "show", "Modhaven öffnen", true, None::<&str>)?;
            let quit = tauri::menu::MenuItem::with_id(app, "quit", "Beenden", true, None::<&str>)?;
            let menu = tauri::menu::Menu::with_items(app, &[&show, &quit])?;
            app.manage(TrayItems(show.clone(), quit.clone()));
            let mut tray = tauri::tray::TrayIconBuilder::with_id("modhaven-tray")
                .tooltip("Modhaven")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| match event.id().as_ref() {
                    "show" => show_main_window(app),
                    "quit" => app.exit(0),
                    _ => {}
                })
                .on_tray_icon_event(|tray, event| {
                    if let tauri::tray::TrayIconEvent::Click { button: tauri::tray::MouseButton::Left, button_state: tauri::tray::MouseButtonState::Up, .. } = event {
                        show_main_window(tray.app_handle());
                    }
                });
            if let Some(icon) = app.default_window_icon() { tray = tray.icon(icon.clone()); }
            tray.build(app)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![fetch_pack_icon, identify_instance_mods, get_blocked_mods, collect_blocked_mods, prepare_instance, search_packs, search_mods, suggest_mods, get_mod_compatibility, get_required_dependencies, search_assets, get_loader_versions, get_minecraft_versions, get_content_versions, get_project_icon, get_pack_versions, check_pack_update, get_java_installations, get_java_folder, set_java_folder, get_system_memory, get_pack_memory_recommendation, get_storage_location, scan_storage_folders, set_storage_location, create_instance, rename_instance, save_instance_settings, get_global_launch_settings, save_global_launch_settings, set_instance_icon, link_instance_pack, export_instance_archive, export_instance_pack, import_instance_archive, install_pack, install_mod, list_instance_mods, set_mod_enabled, remove_mod, get_auth_status, get_minecraft_cosmetics, upload_minecraft_skin, skin_library_list, skin_library_add, skin_library_add_current, skin_library_rename, skin_library_set_variant, skin_library_delete, skin_library_apply, select_minecraft_cape, hide_minecraft_cape, start_microsoft_login, poll_microsoft_login, test_microsoft_login, sign_out_microsoft, launch_instance, delete_instance, get_instance_size, get_pack_stats, find_importable_instances, import_instance_folder, restore_import_icons, open_instance_folder, get_log_path, open_log_folder, set_close_to_tray, set_tray_language, show_window, take_pending_link, take_cli_actions, stop_instance, get_options_sync, set_options_sync, close_to_tray_default, get_discord_rpc, set_discord_rpc, create_instance_shortcut, get_curseforge_pack, frontend_ready, read_log, clear_log])
        .run(tauri::generate_context!())
        .expect("error while running Modhaven");
}

