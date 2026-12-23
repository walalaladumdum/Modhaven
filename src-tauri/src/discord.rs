//! Discord-Rich-Presence.

use crate::*;

/// Anwendungs-ID aus dem Discord-Developer-Portal (öffentlich, kein Geheimnis).
pub(crate) const DISCORD_APP_ID: &str = "1582134344355418156";

pub(crate) struct DiscordState {
    pub(crate) client: Option<discord_rich_presence::DiscordIpcClient>,
    /// (Instanz-ID, Titelzeile, Statuszeile, Startzeit in Sekunden, Unix-Zeit)
    pub(crate) playing: Vec<(String, String, String, i64)>,
}

pub(crate) static DISCORD: Mutex<DiscordState> = Mutex::new(DiscordState { client: None, playing: Vec::new() });

pub(crate) fn discord_enabled(app: &tauri::AppHandle) -> bool {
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
pub(crate) fn discord_refresh(app: &tauri::AppHandle) {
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

pub(crate) fn discord_game_started(app: &tauri::AppHandle, id: &str, name: &str, version: &str, loader: &str) {
    let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let loader_name = { let mut chars = loader.chars(); match chars.next() { Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(), None => "Vanilla".to_string() } };
    if let Ok(mut state) = DISCORD.lock() {
        state.playing.retain(|entry| entry.0 != id);
        state.playing.push((id.to_string(), if ui_german() { format!("Spielt {name}") } else { format!("Playing {name}") }, format!("Minecraft {version} · {loader_name}"), started));
    }
    discord_refresh(app);
}

pub(crate) fn discord_game_stopped(app: &tauri::AppHandle, id: &str) {
    if let Ok(mut state) = DISCORD.lock() { state.playing.retain(|entry| entry.0 != id); }
    discord_refresh(app);
}

#[tauri::command]
pub(crate) fn get_discord_rpc(app: tauri::AppHandle) -> bool { discord_enabled(&app) }

#[tauri::command]
pub(crate) fn set_discord_rpc(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    settings_set(&app, "discordRpc", Value::Bool(enabled))?;
    discord_refresh(&app);
    Ok(())
}
