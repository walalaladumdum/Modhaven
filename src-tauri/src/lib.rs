use futures_util::{join, stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::BTreeMap, fs, io::{BufRead, BufReader, Cursor, Write}, path::{Path, PathBuf}, process::{Command, ExitStatus, Stdio}, time::{Instant, SystemTime, UNIX_EPOCH}};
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
fn default_auto_memory() -> bool { false }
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
    let line = fs::read_to_string("/proc/meminfo").ok()?.lines().find(|line| line.starts_with("MemTotal:"))?;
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

fn safe_memory_limit_mb(total_mb: u64) -> u32 {
    total_mb.saturating_sub(2048).min(total_mb.saturating_mul(3) / 4).max(1024) as u32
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

fn modhaven_config_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let config = app.path().app_config_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&config).map_err(|e| e.to_string())?;
    let legacy = app.path().app_data_dir().map_err(|e| e.to_string())?;
    if legacy != config {
        for name in ["microsoft-profile.json", "storage-root.txt"] {
            let old = legacy.join(name); let new = config.join(name);
            if !new.exists() && old.is_file() { let _ = fs::copy(old, new); }
        }
    }
    Ok(config)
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
    log_file_path(&app).map(|p| p.to_string_lossy().into_owned())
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

fn global_launch_settings_path(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(modhaven_config_dir(app)?.join("launch-settings.json")) }

fn read_global_launch_settings(app: &tauri::AppHandle) -> Result<LaunchSettings, String> {
    let path = global_launch_settings_path(app)?;
    if !path.is_file() { return Ok(LaunchSettings::default()); }
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?).map_err(|e| format!("Globale Startoptionen sind ungültig: {e}"))
}

fn validate_launch_settings(settings: &LaunchSettings) -> Result<(), String> {
    for (name, value) in [("Vor-Befehl", &settings.pre_command), ("Nach-Befehl", &settings.post_command), ("Wrapper", &settings.wrapper_command)] {
        if value.len() > 16_384 { return Err(format!("{name} ist zu lang (maximal 16 KB).")); }
    }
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
    let path = global_launch_settings_path(&app)?;
    fs::write(path, serde_json::to_vec_pretty(&settings).map_err(|e| e.to_string())?).map_err(|e| format!("Globale Startoptionen konnten nicht gespeichert werden: {e}"))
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

fn java_installations() -> Vec<JavaInstallation> {
    let executable = if cfg!(windows) { "where.exe" } else { "which" };
    let java_name = if cfg!(windows) { "java.exe" } else { "java" };
    let mut candidates = Command::new(executable).args(if cfg!(windows) { vec![java_name] } else { vec!["-a", java_name] }).output().ok()
        .filter(|output| output.status.success()).map(|output| String::from_utf8_lossy(&output.stdout).lines().map(PathBuf::from).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(home) = std::env::var_os("JAVA_HOME") { candidates.push(PathBuf::from(home).join("bin").join(java_name)); }
    let mut found = Vec::new();
    for path in candidates {
        let Some((raw, major)) = inspect_java(&path) else { continue; };
        let path_text = path.to_string_lossy().to_string();
        if found.iter().any(|entry: &JavaInstallation| entry.path.eq_ignore_ascii_case(&path_text)) { continue; }
        found.push(JavaInstallation { path: path_text, version: raw.to_string(), major });
    }
    found.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    found
}

fn inspect_java(path: &Path) -> Option<(String, u32)> {
    let output = Command::new(path).arg("-version").output().ok()?;
    if !output.status.success() { return None; }
    let version_text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let raw = version_text.split("version ").nth(1)?.trim().trim_start_matches(['"', '\'']).split(['"', '\'', ' ', '\r', '\n']).next()?;
    let parts = raw.split('.').collect::<Vec<_>>();
    let major = if parts.first() == Some(&"1") { parts.get(1) } else { parts.first() }?.parse::<u32>().ok()?;
    Some((raw.to_string(), major))
}

fn find_compatible_java(major:u32)->Result<PathBuf,String>{
    java_installations().into_iter().find(|java| java.major >= major).map(|java| PathBuf::from(java.path))
        .ok_or_else(||format!("Für Minecraft wird Java {major} oder neuer benötigt. Es wurde keine passende systemweite Java-Installation gefunden."))
}

#[tauri::command]
fn get_java_installations() -> Vec<JavaInstallation> { java_installations() }

#[tauri::command]
async fn launch_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch_instance_blocking(app,&instance_id)).await.map_err(|e|e.to_string())?
}

fn launch_instance_blocking(app:tauri::AppHandle,id:&str)->Result<(),String>{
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
    let instance_settings = LaunchSettings { pre_command: info.pre_command.clone(), post_command: info.post_command.clone(), wrapper_command: info.wrapper_command.clone(), environment_variables: info.environment_variables.clone(), hide_window_when_game_runs: false };
    validate_launch_settings(&global_settings)?;
    validate_launch_settings(&instance_settings)?;

    log_info(&app, "Microsoft-Anmeldung wird geprüft …");
    let client_id = get_auth_status(app.clone())?.client_id;
    if client_id.trim().is_empty() {
        let msg = "Bitte richte zuerst deine Microsoft-App-ID ein.".to_string();
        log_error(&app, &msg);
        return Err(msg);
    }
    let refresh = match auth_entry()?.get_password() {
        Ok(t) => t,
        Err(_) => {
            let msg = "Melde dich zuerst mit deinem Microsoft-Konto an.".to_string();
            log_error(&app, &msg);
            return Err(msg);
        }
    };
    let account_data = match msa::complete_refresh(client_id.trim(), None, &refresh) {
        Ok(a) => { log_info(&app, format!("Microsoft-Anmeldung OK – Spieler: {}", a.name)); a }
        Err(e) => {
            let msg = format!("Microsoft-Anmeldung ist abgelaufen. Bitte melde dich erneut an. ({e})");
            log_error(&app, &msg);
            return Err(msg);
        }
    };
    if !account_data.refresh_token.is_empty() {
        if let Err(e) = auth_entry()?.set_password(&account_data.refresh_token) {
            log_error(&app, format!("Token konnte nicht gespeichert werden: {e}"));
            return Err(format!("Microsoft-Token konnte nicht im Windows-Schlüsselspeicher erneuert werden: {e}"));
        }
    }
    let account = Account::Microsoft { username: account_data.name, uuid: account_data.id, access_token: account_data.access_token };

    let mc_dir = base.join(".minecraft");
    fs::create_dir_all(&mc_dir).map_err(|e| e.to_string())?;
    apply_display_preferences(&mc_dir.join("options.txt"), &info.display_mode, info.window_width, info.window_height)?;

    log_info(&app, format!("Minecraft Vanilla-Dateien werden vorbereitet (Version {}) …", info.version));
    let launcher = Launcher::new(&mc_dir);
    if let Err(e) = launcher.install(InstallRequest::vanilla(&info.version)) {
        let msg = format!("Minecraft-Dateien konnten nicht vorbereitet werden: {e}");
        log_error(&app, &msg);
        return Err(msg);
    }
    log_info(&app, "Vanilla-Dateien OK");

    let java_info = mc_launcher_core::runtime::get_version_runtime_information(&info.version, &mc_dir);
    let java_major = java_info.as_ref().map(|v| v.java_major_version as u32).unwrap_or_else(|| required_java(&info.version));
    log_info(&app, format!("Benötigte Java-Major-Version: {java_major}"));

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
        match find_compatible_java(java_major) {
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
                let runtime_root = app.path().app_data_dir().map_err(|e| e.to_string())?.join("runtimes");
                log_info(&app, format!("Runtime-Zielordner: {}", runtime_root.display()));
                let path = mc_launcher_core::runtime::get_executable_path(&runtime_name, &runtime_root);
                if path.as_ref().is_none_or(|p| !p.is_file()) {
                    log_info(&app, "Runtime fehlt – Download startet jetzt (kann einige Minuten dauern) …");
                    if let Err(e) = mc_launcher_core::runtime::install_jvm_runtime(&runtime_name, &runtime_root, &mc_launcher_core::types::CallbackDict::default()) {
                        let msg = format!("Java {java_major} wird benötigt. Die passende Java-Laufzeit konnte nicht heruntergeladen werden: {e}");
                        log_error(&app, &msg);
                        return Err(msg);
                    }
                    log_info(&app, "Runtime-Download abgeschlossen");
                } else {
                    log_info(&app, "Runtime war bereits vorhanden");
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
        "forge" => Some(LoaderSpec::Forge { version: if info.loader_version.is_empty() { LoaderVersion::Latest } else { LoaderVersion::Exact(info.loader_version.clone()) } }),
        "neoforge" => Some(LoaderSpec::NeoForge { version: if info.loader_version.is_empty() { LoaderVersion::Latest } else { LoaderVersion::Exact(info.loader_version.clone()) } }),
        _ => None,
    };
    log_info(&app, format!("Loader: {:?} / Version: {}", info.loader, info.loader_version));

    log_info(&app, "Modloader + restliche Dateien werden installiert …");
    let install = match launcher.install(InstallRequest {
        minecraft_version: info.version.clone(),
        loader,
        java_executable: Some(java.clone()),
        java: mc_launcher_core::install::JavaInstallPolicy::Auto,
    }) {
        Ok(i) => { log_info(&app, format!("Install OK – version_id: {}", i.version_id)); i }
        Err(e) => {
            let msg = format!("Minecraft konnte nicht vorbereitet werden: {e}");
            log_error(&app, &msg);
            return Err(msg);
        }
    };

    let version = match launcher.load_version(&install.version_id) {
        Ok(v) => v,
        Err(e) => {
            let msg = e.to_string();
            log_error(&app, format!("Version laden fehlgeschlagen: {msg}"));
            return Err(msg);
        }
    };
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
    let system_memory = get_system_memory();
    let max_memory_mb = if info.auto_memory {
        info.author_memory_mb.unwrap_or(system_memory.recommended_mb).min(system_memory.safe_max_mb).max(1024)
    } else { info.max_memory_mb };
    log_info(&app, format!("Speicher: -Xms{}M -Xmx{}M (auto_memory={})", info.min_memory_mb, max_memory_mb, info.auto_memory));
    command.args.insert(0, format!("-Xmx{}M", max_memory_mb));
    command.args.insert(0, format!("-Xms{}M", info.min_memory_mb));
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
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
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
            c
        }
        Err(e) => {
            let msg = format!("Minecraft konnte nicht gestartet werden: {e}");
            log_error(&app, &msg);
            return Err(msg);
        }
    };

    // stdout/stderr in die Modhaven-Logdatei spiegeln
    let app_for_stdout = app.clone();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().flatten() {
                write_log(&app_for_stdout, "MC", &line);
            }
        });
    }
    let app_for_stderr = app.clone();
    if let Some(stderr) = child.stderr.take() {
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().flatten() {
                write_log(&app_for_stderr, "MC-ERR", &line);
            }
        });
    }

    let hide_window = global_settings.hide_window_when_game_runs;
    if hide_window { if let Some(window)=app.get_webview_window("main") { let _=window.hide(); } }
    let started_at = Instant::now();
    let manifest_path = base.join("modhaven-instance.json");
    let app_for_monitor = app.clone();
    let mut post_hooks = Vec::new();
    if !instance_settings.post_command.trim().is_empty() { post_hooks.push(("Instanz-Nach-Befehl".to_string(), instance_settings.post_command)); }
    if !global_settings.post_command.trim().is_empty() { post_hooks.push(("Globaler Nach-Befehl".to_string(), global_settings.post_command)); }
    let working_dir = command.working_dir;
    let hook_log_path = base.join("modhaven-hook-errors.log");
    std::thread::spawn(move || {
        let exit_code = child.wait().ok().and_then(|status| status.code()).unwrap_or(-1);
        let elapsed = started_at.elapsed().as_secs();
        if exit_code == 0 {
            log_info(&app_for_monitor, format!("Minecraft beendet (Exit-Code 0, Laufzeit {elapsed}s)"));
        } else {
            log_error(&app_for_monitor, format!("Minecraft beendet mit Exit-Code {exit_code} (Laufzeit {elapsed}s) – siehe MC/MC-ERR Zeilen oben"));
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
        fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(recommendation)
}

async fn search_modrinth(query: &str, version: &str, loader: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder()
        .user_agent("Modhaven/0.2 (modpack launcher)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut facets = vec![vec![format!("project_type:{project_type}")]];
    if !version.is_empty() { facets.push(vec![format!("versions:{version}")]); }
    if !loader.is_empty() && project_type == "mod" { facets.push(vec![format!("categories:{loader}")]); }
    let facets = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    let mut request = client.get("https://api.modrinth.com/v2/search")
        .query(&[("limit", "40"), ("index", if query.is_empty() { "downloads" } else { "relevance" }), ("facets", &facets)]);
    if !query.is_empty() { request = request.query(&[("query", query)]); }
    let response: Value = request.send().await.map_err(|e| format!("Modrinth: {e}"))?
        .error_for_status().map_err(|e| format!("Modrinth: {e}"))?
        .json().await.map_err(|e| format!("Modrinth: {e}"))?;
    let packs: Vec<Pack> = response.get("hits").and_then(Value::as_array).into_iter().flatten().map(|hit| {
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
            score: number(hit, "follows"),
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
    Ok(details)
}

async fn search_curseforge(query: &str, version: &str, loader: &str, key: &str, class_id: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    if key.trim().is_empty() { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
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
    let app_config = modhaven_config_dir(app)?;
    let setting = app_config.join("storage-root.txt");
    let default_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let root = fs::read_to_string(&setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or(default_data);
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
    let app_config = modhaven_config_dir(&app)?;
    let setting = app_config.join("storage-root.txt");
    let root = fs::read_to_string(setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or(app.path().app_data_dir().map_err(|e|e.to_string())?.to_string_lossy().to_string());
    Ok(root)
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
    let app_config = modhaven_config_dir(&app)?;
    let setting = app_config.join("storage-root.txt");
    let default_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let current_root = fs::read_to_string(&setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or(default_data);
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
        fs::write(&setting, target_root.to_string_lossy().as_bytes()).map_err(|e| format!("Speicherort konnte nicht gespeichert werden: {e}"))?;
        if !adopting_existing && source.exists() { let _ = fs::remove_dir_all(&source); }
    } else {
        fs::write(&setting, target_root.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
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
    let info = InstanceInfo { id, name: clean_name.to_string(), version, loader, loader_version, project_id: String::new(), pack_version_id: String::new(), pack_version_label: String::new(), java_path: String::new(), min_memory_mb: default_min_memory(), max_memory_mb: default_max_memory(), auto_memory: true, author_memory_mb: None, source: "Eigenes Modpack".into(), path: path.to_string_lossy().to_string(), mods: Vec::new(), icon: String::new(), pre_command: String::new(), post_command: String::new(), wrapper_command: String::new(), environment_variables: BTreeMap::new(), display_mode: "default".into(), window_width: default_window_width(), window_height: default_window_height(), play_time_seconds: 0 };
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
fn save_instance_settings(app: tauri::AppHandle, instance_id: String, java_path: String, min_memory_mb: u32, max_memory_mb: u32, auto_memory: bool, pre_command: String, post_command: String, wrapper_command: String, environment_variables: BTreeMap<String, String>, display_mode: String, window_width: u32, window_height: u32) -> Result<InstanceInfo, String> {
    if !(512..=32768).contains(&min_memory_mb) || !(1024..=65536).contains(&max_memory_mb) || min_memory_mb > max_memory_mb {
        return Err("Der Arbeitsspeicher muss zwischen 512 MB und 32 GB (Minimum) sowie 1 und 64 GB (Maximum) liegen; das Minimum darf nicht größer als das Maximum sein.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let launch_settings = LaunchSettings { pre_command: pre_command.clone(), post_command: post_command.clone(), wrapper_command: wrapper_command.clone(), environment_variables: environment_variables.clone(), hide_window_when_game_runs: false };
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
    let icon_file=base.join(format!("instance-icon.{ext}"));
    fs::write(&icon_file,&bytes).map_err(|e|e.to_string())?;
    info.icon=format!("data:{mime};base64,{}",encode_base64(&bytes));
    fs::write(&manifest,serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(info)
}

#[tauri::command]
async fn get_loader_versions(minecraft_version: String, loader: String) -> Result<Vec<LoaderRelease>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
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
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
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
    if !["Modrinth", "CurseForge"].contains(&info.source.as_str()) || info.project_id.is_empty() {
        return Err("Für diese Instanz sind keine Modpack-Projektdaten gespeichert. Sie muss neu installiert werden, damit Modhaven Updates zuordnen kann.".into());
    }
    if info.pack_version_id.is_empty() { return Err("Die installierte Pack-Version ist nicht gespeichert. Modhaven kann Updates für diese Instanz nicht zuordnen.".into()); }
    let pack = Pack { source:info.source.clone(), id:info.project_id.clone(), slug:String::new(), title:info.name.clone(), description:String::new(), icon:String::new(), url:String::new(), downloads:0, version:info.version.clone(), loader:info.loader.clone(), score:0 };
    let releases = get_pack_versions(pack, curseforge_key).await?;
    let Some(latest) = releases.first() else { return Ok(None); };
    if latest.id == info.pack_version_id { return Ok(None); }
    Ok(Some(PackUpdate { instance_id, current_label:if info.pack_version_label.is_empty(){info.pack_version_id}else{info.pack_version_label}, latest_label:latest.label.clone(), game_version:latest.game_version.clone(), loader:latest.loader.clone() }))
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

fn copy_folder_contents(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.exists() { return Ok(()); }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path(); let to = destination.join(entry.file_name());
        if from.is_dir() { copy_folder_contents(&from, &to)?; }
        else if from.is_file() { fs::copy(from, to).map_err(|e| e.to_string())?; }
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

async fn import_modrinth_pack(client: &reqwest::Client, stage: &Path, instance_path: &Path) -> Result<(String, String), String> {
    let index_path = stage.join("modrinth.index.json");
    let index: Value = serde_json::from_slice(&fs::read(&index_path).map_err(|_| "Das Modrinth-Archiv enthält keine Indexdatei.")?).map_err(|e| e.to_string())?;
    let dependencies = index.get("dependencies").unwrap_or(&Value::Null);
    let minecraft = text(dependencies, "minecraft");
    let loader = ["fabric-loader", "forge", "neoforge", "quilt-loader"].iter().find_map(|name| {
        let value = text(dependencies, name); if value.is_empty() { None } else { Some(format!("{name} {value}")) }
    }).unwrap_or_default();
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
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
        let response = client.get(url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        fs::write(target, bytes).map_err(|e| e.to_string())?;
    }
    copy_folder_contents(&stage.join("overrides"), &minecraft_dir)?;
    copy_folder_contents(&stage.join("client-overrides"), &minecraft_dir)?;
    Ok((minecraft, loader))
}

async fn import_curseforge_pack(client: &reqwest::Client, stage: &Path, instance_path: &Path, key: &str) -> Result<(String, String), String> {
    let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|_| "Das CurseForge-Archiv enthält keine manifest.json.")?).map_err(|e| e.to_string())?;
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let overrides = text(&manifest, "overrides"); if !overrides.is_empty() { copy_folder_contents(&stage.join(safe_archive_subpath(&overrides)?), &minecraft_dir)?; }
    let mods_dir = minecraft_dir.join("mods"); fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
        if file.get("required").and_then(Value::as_bool) == Some(false) { continue; }
        let project_id = file.get("projectID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        let file_id = file.get("fileID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        if project_id.is_empty() || file_id.is_empty() { continue; }
        if key.trim().is_empty() { return Err("Dieses CurseForge-Archiv verweist auf Downloads. Verbinde zuerst deinen CurseForge-API-Key; Dateien im Ordner overrides funktionieren auch ohne Key.".into()); }
        let result_response = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}/download-url")).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
        if !result_response.status().is_success() { return Err(curseforge_download_error(result_response.status(), "eine Modpack-Datei")); }
        let result: Value = result_response.json().await.map_err(|e| e.to_string())?;
        let Some(url) = result.get("data").and_then(Value::as_str) else { continue; };
        let response = client.get(url).send().await.map_err(|e| e.to_string())?;
        if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "eine Modpack-Datei")); }
        let response = response.error_for_status().map_err(|e| e.to_string())?;
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        fs::write(mods_dir.join(format!("{project_id}-{file_id}.jar")), bytes).map_err(|e| e.to_string())?;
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
        let base = PathBuf::from(&instance.path);
        let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (modpack import)").build().map_err(|e| e.to_string())?;
        let result = if is_modrinth { import_modrinth_pack(&client, &stage, &base).await }
            else { import_curseforge_pack(&client, &stage, &base, &curseforge_key).await };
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
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2 (modpack launcher)").build().map_err(|e| e.to_string())?;
    let url = pack_archive_url(&client, &pack, &curseforge_key, &pack_version_id).await?;
    let response = client.get(url).send().await.map_err(|e| format!("Pack-Download: {e}"))?;
    if pack.source == "CurseForge" && !response.status().is_success() { return Err(curseforge_download_error(response.status(), "dieses Modpack")); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let archive = response.bytes().await.map_err(|e| e.to_string())?;
    let mut instance = create_instance(app, instance_name, pack.version.clone(), pack.loader.clone(), String::new())?;
    let base = PathBuf::from(&instance.path);
    let stage = base.join(".modhaven-import");
    let result = async {
        extract_zip(&archive, &stage)?;
        let manifest_memory = if stage.join("manifest.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("manifest.json")).map_err(|e| e.to_string())?).ok().and_then(|manifest| curseforge_manifest_memory_mb(&manifest))
        } else if stage.join("modrinth.index.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("modrinth.index.json")).map_err(|e| e.to_string())?).ok().and_then(|index| index.get("modhaven").and_then(|v| v.get("recommendedMemoryMb")).and_then(Value::as_u64).map(|v| v as u32).or_else(|| parse_author_memory_mb(&text(&index, "summary"))))
        } else { None };
        instance.author_memory_mb = manifest_memory.or(get_author_memory_recommendation(&client, &pack, &curseforge_key).await);
        let (version, loader) = if stage.join("modrinth.index.json").exists() {
            import_modrinth_pack(&client, &stage, &base).await?
        } else {
            import_curseforge_pack(&client, &stage, &base, &curseforge_key).await?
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
    let client=reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e|e.to_string())?;
    content_versions(&client,&project,&version,&loader.to_lowercase(),&curseforge_key,&kind).await
}

#[tauri::command]
async fn get_project_icon(source:String,project_id:String,curseforge_key:String)->Result<String,String>{
    let client=reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e|e.to_string())?;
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

#[tauri::command]
async fn install_mod(app: tauri::AppHandle, instance_id: String, mod_project: Pack, version: String, loader: String, curseforge_key: String, kind: String, file_version_id: String, version_label: String, replace_file: String) -> Result<InstalledMod, String> {
    if instance_id.trim().is_empty() { return Err("Ungültige Instanz.".into()); }
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let instance_root = &base;
    if !instance_root.is_dir() { return Err("Instanzordner wurde nicht gefunden. Öffne die Instanz erneut.".into()); }
    fs::create_dir_all(&root).map_err(|e| format!("Zielordner konnte nicht erstellt werden: {e}"))?;
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2 (mod manager)").build().map_err(|e| e.to_string())?;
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

#[tauri::command]
fn list_instance_mods(app: tauri::AppHandle, instance_id: String) -> Result<Vec<InstalledMod>, String> {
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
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
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![search_packs, search_mods, search_assets, get_loader_versions, get_minecraft_versions, get_content_versions, get_project_icon, get_pack_versions, check_pack_update, get_java_installations, get_system_memory, get_pack_memory_recommendation, get_storage_location, scan_storage_folders, set_storage_location, create_instance, rename_instance, save_instance_settings, get_global_launch_settings, save_global_launch_settings, set_instance_icon, export_instance_archive, export_instance_pack, import_instance_archive, install_pack, install_mod, list_instance_mods, set_mod_enabled, remove_mod, get_auth_status, get_minecraft_cosmetics, upload_minecraft_skin, select_minecraft_cape, hide_minecraft_cape, start_microsoft_login, poll_microsoft_login, test_microsoft_login, sign_out_microsoft, launch_instance, get_log_path, read_log, clear_log])
        .run(tauri::generate_context!())
        .expect("error while running Modhaven");
}

