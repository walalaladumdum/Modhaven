//! Fenster, Tray, Deep-Link (curseforge://, modrinth://).

use crate::*;

pub(crate) static PENDING_LINK: Mutex<Option<(String, String)>> = Mutex::new(None);
pub(crate) static PENDING_MODRINTH: Mutex<Option<(String, String)>> = Mutex::new(None);

/// Verarbeitet modrinth://<Art>/<Name>, z. B. modrinth://mod/fabulously-optimized (Modrinth nutzt "mod" auch für Modpacks;
/// die tatsächliche Art liefert erst die Schnittstelle).
pub(crate) fn handle_modrinth_link(app: &tauri::AppHandle, url: &str) {
    if !url.to_ascii_lowercase().starts_with("modrinth:") { return; }
    let rest = url["modrinth:".len()..].trim_start_matches('/');
    let mut parts = rest.split(['/', '?', '#']);
    let kind = parts.next().unwrap_or("").to_ascii_lowercase();
    let slug = parts.next().unwrap_or("").to_string();
    if !["mod", "modpack", "resourcepack", "shader", "datapack", "plugin"].contains(&kind.as_str()) { return; }
    if slug.is_empty() || slug.len() > 64 || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return; }
    if let Ok(mut pending) = PENDING_MODRINTH.lock() { *pending = Some((kind, slug)); }
    show_main_window(app);
    let _ = app.emit("modrinth-link", ());
}

#[tauri::command]
pub(crate) fn take_pending_modrinth_link() -> Option<(String, String)> {
    PENDING_MODRINTH.lock().ok().and_then(|mut pending| pending.take())
}

const LINK_SCHEMES: [&str; 2] = ["curseforge", "modrinth"];

/// Windows: Die CurseForge- und die Modrinth-App tragen ihren Link-Typ nicht bei jedem Start neu ein. Damit sie ihn nach dem Ausschalten
/// wieder bekommen, sichern wir einen fremden Eintrag (HKCU\Software\Classes\<Typ>) vor dem Überschreiben in eine .reg-Datei und
/// spielen ihn beim Ausschalten zurück. Ein Eintrag, der schon auf Modhaven zeigt, wird nicht gesichert.
#[cfg(windows)]
mod handler_backup {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    fn reg(args: &[&str]) -> Option<std::process::Output> {
        Command::new("reg").args(args).creation_flags(0x0800_0000).output().ok()
    }

    fn backup_path(app: &tauri::AppHandle, scheme: &str) -> Result<PathBuf, String> {
        Ok(modhaven_config_dir(app)?.join(format!("{scheme}-handler-backup.reg")))
    }

    pub(super) fn save(app: &tauri::AppHandle, scheme: &str) {
        let Ok(path) = backup_path(app, scheme) else { return };
        if path.exists() { return; }
        let key = format!(r"HKCU\Software\Classes\{scheme}");
        let command_key = format!(r"{key}\shell\open\command");
        let Some(existing) = reg(&["query", &command_key, "/ve"]).filter(|o| o.status.success()) else { return };
        if String::from_utf8_lossy(&existing.stdout).to_ascii_lowercase().contains("modhaven") { return; }
        let ok = reg(&["export", &key, &path.to_string_lossy(), "/y"]).map(|o| o.status.success()).unwrap_or(false);
        log_info(app, format!("{scheme}://: bisherigen Eintrag {}.", if ok { "gesichert" } else { "konnte nicht gesichert werden" }));
    }

    pub(super) fn restore(app: &tauri::AppHandle, scheme: &str) {
        let Ok(path) = backup_path(app, scheme) else { return };
        if !path.exists() { return; }
        let ok = reg(&["import", &path.to_string_lossy()]).map(|o| o.status.success()).unwrap_or(false);
        if ok { let _ = fs::remove_file(&path); }
        log_info(app, format!("{scheme}://: bisheriger Eintrag {}.", if ok { "wiederhergestellt" } else { "konnte nicht wiederhergestellt werden" }));
    }
}

/// Beim Start: Schemata, die der Nutzer eingeschaltet hat, wieder beim System eintragen (nur Windows; unter Linux stehen sie als
/// mögliche Anwendung in der Desktop-Datei und werden nicht als Standard gesetzt, damit CurseForge-/Modrinth-App ihre Links behalten).
/// Ausgeschaltetes wird hier nicht angefasst, nur beim Umschalten in den Einstellungen.
pub(crate) fn apply_link_registration(app: &tauri::AppHandle) {
    #[cfg(windows)]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        for scheme in LINK_SCHEMES {
            if settings_read(app).get(&format!("{scheme}Links")).and_then(Value::as_bool).unwrap_or(false) {
                handler_backup::save(app, scheme);
                if let Err(error) = app.deep_link().register(scheme) { log_error(app, format!("{scheme}://-Links: Registrierung fehlgeschlagen: {error}")); }
            }
        }
    }
    #[cfg(not(windows))]
    let _ = app;
}

#[tauri::command]
pub(crate) fn get_link_handler(app: tauri::AppHandle, scheme: String) -> bool {
    LINK_SCHEMES.contains(&scheme.as_str()) && settings_read(&app).get(&format!("{scheme}Links")).and_then(Value::as_bool).unwrap_or(false)
}

#[tauri::command]
pub(crate) fn set_link_handler(app: tauri::AppHandle, scheme: String, enabled: bool) -> Result<(), String> {
    if !LINK_SCHEMES.contains(&scheme.as_str()) { return Err("Unbekannter Link-Typ.".into()); }
    settings_set(&app, &format!("{scheme}Links"), Value::Bool(enabled))?;
    #[cfg(windows)]
    {
        use tauri_plugin_deep_link::DeepLinkExt;
        if enabled { handler_backup::save(&app, &scheme); }
        let result = if enabled { app.deep_link().register(&scheme) } else if app.deep_link().is_registered(&scheme).unwrap_or(false) { app.deep_link().unregister(&scheme) } else { Ok(()) };
        if !enabled { handler_backup::restore(&app, &scheme); }
        result.map_err(|e| format!("{scheme}://-Links: {e}"))?;
    }
    Ok(())
}

/// Verarbeitet curseforge://install?addonId=...&fileId=...
pub(crate) fn handle_curseforge_link(app: &tauri::AppHandle, url: &str) {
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

/// Fängt im Fenster Navigationen zu `curseforge://` ab (Knopf „Installieren“ auf einer CurseForge-Seite): Der Link wird direkt
/// verarbeitet, die leere Seite (WebKitGTK) entsteht nicht, und das Fenster geht zurück zur App.
pub(crate) fn navigation_plugin() -> tauri::plugin::TauriPlugin<tauri::Wry> {
    tauri::plugin::Builder::<tauri::Wry>::new("modhaven-navigation")
        .on_navigation(|webview, url| {
            let curseforge = url.scheme().eq_ignore_ascii_case("curseforge");
            if curseforge || url.scheme().eq_ignore_ascii_case("modrinth") {
                if curseforge { handle_curseforge_link(webview.app_handle(), url.as_str()); } else { handle_modrinth_link(webview.app_handle(), url.as_str()); }
                // Zurück zur App (nicht history.back(): auf WebKitGTK bleibt die CurseForge-Seite sonst stehen und nichts passiert sichtbar).
                // Beim Laden nimmt die App den wartenden Link auf und öffnet den Installationsdialog.
                let app_url = if cfg!(debug_assertions) { webview.app_handle().config().build.dev_url.clone() } else { None }
                    .unwrap_or_else(|| tauri::Url::parse(if cfg!(windows) { "http://tauri.localhost/" } else { "tauri://localhost/" }).expect("gültige URL"));
                let window = webview.clone();
                std::thread::spawn(move || { let _ = window.navigate(app_url); });
                return false;
            }
            true
        })
        .build()
}

#[tauri::command]
pub(crate) fn take_pending_link() -> Option<(String, String)> {
    PENDING_LINK.lock().ok().and_then(|mut pending| pending.take())
}

pub(crate) static CLOSE_TO_TRAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(!cfg!(debug_assertions) && !cfg!(target_os = "linux"));

pub(crate) static FRONTEND_READY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub(crate) fn frontend_ready() {
    FRONTEND_READY.store(true, std::sync::atomic::Ordering::Relaxed);
}

#[tauri::command]
pub(crate) fn set_close_to_tray(enabled: bool) {
    CLOSE_TO_TRAY.store(enabled && !cfg!(debug_assertions), std::sync::atomic::Ordering::Relaxed);
}

pub(crate) struct TrayItems(pub(crate) tauri::menu::MenuItem<tauri::Wry>, pub(crate) tauri::menu::MenuItem<tauri::Wry>);

#[tauri::command]
pub(crate) fn set_tray_language(items: tauri::State<'_, TrayItems>, lang: String) {
    UI_LANG.store(if lang == "de" { 1 } else { 2 }, std::sync::atomic::Ordering::Relaxed);
    let (show, quit) = if lang == "de" { ("Modhaven anzeigen / ausblenden", "Beenden") } else { ("Show / hide Modhaven", "Quit") };
    let _ = items.0.set_text(show);
    let _ = items.1.set_text(quit);
}

/// Startet der Nutzer nur ein Modpack (--launch) und blendet Modhaven beim Spielen aus, bleibt das Fenster von Anfang an unsichtbar.
pub(crate) fn quiet_launch(app: &tauri::AppHandle, cli: &CliArgs) -> bool {
    cli.launch.is_some() && cli.show.is_none() && cli.import.is_empty()
        && read_global_launch_settings(app).map(|s| s.hide_window_when_game_runs).unwrap_or(false)
}

#[tauri::command]
pub(crate) fn show_window(app: tauri::AppHandle) { show_main_window(&app); }

/// Zeigt das Fenster, wenn es verborgen oder minimiert ist, sonst blendet es es aus (Tray-Symbol und -Menü).
pub(crate) fn toggle_main_window(app: &tauri::AppHandle) {
    let Some(window) = app.get_webview_window("main") else { return };
    if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false) { let _ = window.hide(); } else { show_main_window(app); }
}

#[tauri::command]
pub(crate) fn quit_app(app: tauri::AppHandle) { app.exit(0); }

pub(crate) fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Ob „Beim Schließen im Tray weiterlaufen“ ohne eigene Wahl an sein soll: nicht unter GNOME, dessen Tray-Symbole
/// nur mit einer Erweiterung sichtbar sind (sonst käme man nicht mehr an das versteckte Fenster).
#[tauri::command]
pub(crate) fn close_to_tray_default() -> bool {
    #[cfg(target_os = "linux")]
    { !std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_uppercase().contains("GNOME") }
    #[cfg(not(target_os = "linux"))]
    { true }
}
