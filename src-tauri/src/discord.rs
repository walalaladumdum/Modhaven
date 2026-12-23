//! Discord-Rich-Presence.

use crate::*;

/// Anwendungs-ID aus dem Discord-Developer-Portal (öffentlich, kein Geheimnis).
pub(crate) const DISCORD_APP_ID: &str = "1582134344355418156";

pub(crate) struct DiscordState {
    pub(crate) conns: Vec<ipc::Conn>,
    /// (Instanz-ID, Titelzeile, Statuszeile, Startzeit in Unix-Sekunden)
    pub(crate) playing: Vec<(String, String, String, i64)>,
}

pub(crate) static DISCORD: Mutex<DiscordState> = Mutex::new(DiscordState { conns: Vec::new(), playing: Vec::new() });

/// Verbindung zu Discord. Unter Linux/macOS eigene Umsetzung: Sie spricht **jeden** vorhandenen `discord-ipc-N`-Socket an
/// (nicht nur den ersten, den die Bibliothek nimmt – dort kann ein anderes Programm lauschen, z. B. eine RPC-Brücke), liest die
/// Antworten und meldet sie im Log. Unter Windows bleibt die Bibliothek `discord-rich-presence`.
#[cfg(unix)]
pub(crate) mod ipc {
    use serde_json::{json, Value};
    use std::io::{Read, Write};
    use std::os::unix::net::UnixStream;
    use std::path::PathBuf;
    use std::time::Duration;

    pub(crate) struct Conn {
        path: PathBuf,
        stream: UnixStream,
    }

    fn candidates() -> Vec<PathBuf> {
        const KEYS: [&str; 4] = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"];
        const SUBPATHS: [&str; 7] = [
            "",
            "app/com.discordapp.Discord/",
            "app/dev.vencord.Vesktop/",
            ".flatpak/com.discordapp.Discord/xdg-run/",
            ".flatpak/dev.vencord.Vesktop/xdg-run/",
            "snap.discord-canary/",
            "snap.discord/",
        ];
        let mut found: Vec<PathBuf> = Vec::new();
        for key in KEYS {
            let Ok(base) = std::env::var(key) else { continue };
            let base = PathBuf::from(base);
            if !base.is_dir() { continue; }
            for number in 0..10 {
                for sub in SUBPATHS {
                    let path = base.join(sub).join(format!("discord-ipc-{number}"));
                    if path.exists() && !found.contains(&path) { found.push(path); }
                }
            }
        }
        found
    }

    fn write_frame(stream: &mut UnixStream, opcode: u32, data: &Value) -> std::io::Result<()> {
        let body = data.to_string();
        let mut frame = Vec::with_capacity(8 + body.len());
        frame.extend_from_slice(&opcode.to_le_bytes());
        frame.extend_from_slice(&(body.len() as u32).to_le_bytes());
        frame.extend_from_slice(body.as_bytes());
        stream.write_all(&frame)
    }

    fn read_frame(stream: &mut UnixStream) -> Result<(u32, Value), String> {
        let mut header = [0u8; 8];
        stream.read_exact(&mut header).map_err(|error| if matches!(error.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) { "keine Antwort innerhalb von 3 Sekunden".to_string() } else { error.to_string() })?;
        let opcode = u32::from_le_bytes([header[0], header[1], header[2], header[3]]);
        let length = u32::from_le_bytes([header[4], header[5], header[6], header[7]]) as usize;
        if length > 1_000_000 { return Err("ungültige Antwort".into()); }
        let mut body = vec![0u8; length];
        stream.read_exact(&mut body).map_err(|error| error.to_string())?;
        let value = serde_json::from_slice::<Value>(&body).map_err(|error| error.to_string())?;
        Ok((opcode, value))
    }

    /// Kurzfassung einer Antwort für das Log.
    fn describe(opcode: u32, value: &Value) -> String {
        let evt = value.get("evt").and_then(Value::as_str).unwrap_or("-");
        let cmd = value.get("cmd").and_then(Value::as_str).unwrap_or("-");
        let mut text = format!("op {opcode}, cmd {cmd}, evt {evt}");
        if let Some(data) = value.get("data") {
            if let Some(code) = data.get("code") { text.push_str(&format!(", Fehlercode {code}")); }
            if let Some(message) = data.get("message").and_then(Value::as_str) { text.push_str(&format!(", {message}")); }
        }
        text
    }

    /// Verbindet zu allen vorhandenen Sockets und führt den Handshake durch. Jede Zeile von `log` landet im Log.
    pub(crate) fn connect_all(client_id: &str, log: &dyn Fn(String)) -> Vec<Conn> {
        let paths = candidates();
        if paths.is_empty() { log("Discord: kein discord-ipc-Socket gefunden – läuft Discord?".into()); }
        let mut conns = Vec::new();
        for path in paths {
            let mut stream = match UnixStream::connect(&path) {
                Ok(stream) => stream,
                Err(error) => { log(format!("Discord: {} nicht erreichbar ({error}).", path.display())); continue; }
            };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
            let _ = stream.set_write_timeout(Some(Duration::from_secs(3)));
            if let Err(error) = write_frame(&mut stream, 0, &json!({ "v": 1, "client_id": client_id })) {
                log(format!("Discord: Handshake an {} fehlgeschlagen ({error}).", path.display()));
                continue;
            }
            match read_frame(&mut stream) {
                Ok((opcode, value)) if opcode == 1 && value.get("evt").and_then(Value::as_str) == Some("READY") => {
                    let user = value.pointer("/data/user/username").and_then(Value::as_str).unwrap_or("?");
                    log(format!("Discord: {} verbunden (READY, Benutzer {user}).", path.display()));
                    conns.push(Conn { path, stream });
                }
                Ok((opcode, value)) => log(format!("Discord: {} antwortet unerwartet ({}).", path.display(), describe(opcode, &value))),
                Err(error) => log(format!("Discord: {} antwortet nicht auf den Handshake ({error}).", path.display())),
            }
        }
        conns
    }

    impl Conn {
        pub(crate) fn name(&self) -> String { self.path.display().to_string() }

        /// Schickt `SET_ACTIVITY` und liest die Antwort. `Ok` enthält die Kurzfassung der Antwort.
        pub(crate) fn send_activity(&mut self, payload: Value) -> Result<String, String> {
            write_frame(&mut self.stream, 1, &payload).map_err(|error| error.to_string())?;
            let (opcode, value) = read_frame(&mut self.stream)?;
            let text = describe(opcode, &value);
            if value.get("evt").and_then(Value::as_str) == Some("ERROR") { Err(text) } else { Ok(text) }
        }

        pub(crate) fn close(self) { let _ = self.stream.shutdown(std::net::Shutdown::Both); }
    }
}

#[cfg(not(unix))]
pub(crate) mod ipc {
    use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
    use serde_json::Value;

    pub(crate) struct Conn { client: DiscordIpcClient }

    pub(crate) fn connect_all(client_id: &str, log: &dyn Fn(String)) -> Vec<Conn> {
        let mut client = DiscordIpcClient::new(client_id);
        match client.connect() {
            Ok(()) => { log("Discord: Verbindung hergestellt.".into()); vec![Conn { client }] }
            Err(error) => { log(format!("Discord ist nicht erreichbar – der Status wird nicht angezeigt. ({error})")); Vec::new() }
        }
    }

    impl Conn {
        pub(crate) fn name(&self) -> String { "Discord".into() }
        pub(crate) fn send_activity(&mut self, payload: Value) -> Result<String, String> {
            self.client.send(payload, 1).map(|_| "gesendet".to_string()).map_err(|error| error.to_string())
        }
        pub(crate) fn close(mut self) { let _ = self.client.close(); }
    }
}

pub(crate) fn discord_enabled(app: &tauri::AppHandle) -> bool {
    settings_read(app).get("discordRpc").and_then(Value::as_bool).unwrap_or(false)
}

/// Die Nachricht `SET_ACTIVITY`, so aufgebaut wie bei `pypresence` (läuft nachweislich auch unter Linux): Die Bibliothek
/// `discord-rich-presence` lässt `type`, `status_display_type` und `instance` weg. `activity` ist `None`, um den Status zu entfernen.
fn discord_activity_payload(activity: Option<(&str, &str, i64)>) -> Value {
    let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let activity = match activity {
        Some((details, status, started)) => serde_json::json!({
            "type": 0,
            "status_display_type": 0,
            "state": status,
            "details": details,
            "timestamps": { "start": started },
            "assets": { "large_image": "modhaven", "large_text": "Modhaven" },
            "instance": true
        }),
        None => Value::Null,
    };
    serde_json::json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": format!("modhaven-{nonce}")
    })
}

/// Entfernt den Status und schließt alle Verbindungen.
fn discord_disconnect(state: &mut DiscordState) {
    for mut conn in state.conns.drain(..) {
        let _ = conn.send_activity(discord_activity_payload(None));
        conn.close();
    }
}

/// Zeigt die zuletzt gestartete laufende Instanz in Discord an – oder entfernt den Status.
pub(crate) fn discord_refresh(app: &tauri::AppHandle) {
    let enabled = discord_enabled(app);
    let Ok(mut state) = DISCORD.lock() else { return; };
    let Some((_, details, status, started)) = state.playing.last().cloned() else {
        discord_disconnect(&mut state);
        return;
    };
    if !enabled {
        log_info(app, "Discord: Status ist in den Einstellungen ausgeschaltet.");
        discord_disconnect(&mut state);
        return;
    }
    for attempt in 0..2 {
        if state.conns.is_empty() {
            state.conns = ipc::connect_all(DISCORD_APP_ID, &|line| log_info(app, line));
            if state.conns.is_empty() { return; }
        }
        let mut delivered = false;
        let mut kept = Vec::new();
        for mut conn in std::mem::take(&mut state.conns) {
            match conn.send_activity(discord_activity_payload(Some((&details, &status, started)))) {
                Ok(answer) => { log_info(app, format!("Discord: Status an {} gesendet ({answer}).", conn.name())); delivered = true; kept.push(conn); }
                Err(error) => { log_info(app, format!("Discord: Status an {} nicht gesetzt ({error}).", conn.name())); conn.close(); }
            }
        }
        state.conns = kept;
        if delivered || attempt == 1 { return; }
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
