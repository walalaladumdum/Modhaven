//! Microsoft-Anmeldung und Zwischenspeicher.

use crate::*;

pub(crate) const MICROSOFT_CLIENT_ID: &str = "aaa548d4-2e15-4914-bbd8-1a2afa11f10c";

pub(crate) fn auth_entry() -> Result<keyring::Entry, String> { keyring::Entry::new("Modhaven", "microsoft-refresh-token").map_err(|e| e.to_string()) }

pub(crate) fn auth_profile_path(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(modhaven_config_dir(app)?.join("microsoft-profile.json")) }

#[tauri::command]
pub(crate) fn get_auth_status(app: tauri::AppHandle) -> Result<AuthStatus, String> {
    let client_id=MICROSOFT_CLIENT_ID.to_string();
    let profile=fs::read(auth_profile_path(&app)?).ok().and_then(|data|serde_json::from_slice(&data).ok());
    let connected=auth_entry().ok().and_then(|entry|entry.get_password().ok()).is_some();
    Ok(AuthStatus{client_id,profile,connected})
}

#[tauri::command]
pub(crate) async fn start_microsoft_login(app: tauri::AppHandle) -> Result<DeviceLoginStart, String> {
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Bitte richte zuerst deine Microsoft-App-ID ein.".into());}
    let response=reqwest::Client::new().post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id",client_id.trim()),("scope","XboxLive.signin offline_access")]).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    let data:DeviceCodeResponse=response.json().await.map_err(|e|e.to_string())?;
    Ok(DeviceLoginStart{device_code:data.device_code,user_code:data.user_code,verification_uri:data.verification_uri,message:data.message,interval:data.interval.max(3)})
}

#[tauri::command]
pub(crate) async fn poll_microsoft_login(app: tauri::AppHandle, device_code: String) -> Result<DeviceLoginPoll, String> {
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
pub(crate) fn sign_out_microsoft(app: tauri::AppHandle) -> Result<(), String> {
    match auth_entry()?.delete_credential(){Ok(())|Err(keyring::Error::NoEntry)=>{},Err(e)=>return Err(e.to_string())}
    let path=auth_profile_path(&app)?; if path.exists(){fs::remove_file(path).map_err(|e|e.to_string())?;} Ok(())
}

#[tauri::command]
pub(crate) async fn test_microsoft_login(app: tauri::AppHandle) -> Result<AuthProfile, String> {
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

pub(crate) fn refresh_minecraft_session(app: &tauri::AppHandle) -> Result<mc_launcher_core::types::microsoft_types::CompleteLoginResponse, String> {
    let refresh = auth_entry()?.get_password().map_err(|_| "Kein Microsoft-Konto verbunden. Bitte melde dich erneut an.".to_string())?;
    let session = msa::complete_refresh(MICROSOFT_CLIENT_ID, None, &refresh).map_err(|e| format!("Minecraft-Anmeldung fehlgeschlagen: {e}"))?;
    if !session.refresh_token.is_empty() {
        auth_entry()?.set_password(&session.refresh_token).map_err(|e| format!("Anmeldedaten konnten nicht erneuert werden: {e}"))?;
    }
    let profile = AuthProfile { id: session.id.clone(), name: session.name.clone() };
    fs::write(auth_profile_path(app)?, serde_json::to_vec(&profile).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(session)
}

#[derive(Clone)]
pub(crate) struct CachedLogin { pub(crate) refresh: String, pub(crate) name: String, pub(crate) id: String, pub(crate) access_token: String, pub(crate) at: Instant }

pub(crate) fn login_cache() -> &'static Mutex<Option<CachedLogin>> {
    static CACHE: OnceLock<Mutex<Option<CachedLogin>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// Meldet bei Microsoft an (oder nutzt den Zwischenspeicher im RAM).
/// Der Zugriffs-Token wird nur im Arbeitsspeicher gehalten (12 Stunden).
pub(crate) fn obtain_login(app: &tauri::AppHandle, launch_id: Option<&str>) -> Result<(String, String, String), String> {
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
