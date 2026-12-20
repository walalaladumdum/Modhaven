//! Kommandozeile (--launch, --help, …).

use crate::*;

pub(crate) const CLI_HELP: &str = "Modhaven - Minecraft-Launcher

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

pub(crate) const CLI_HELP_EN: &str = "Modhaven - Minecraft launcher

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

pub(crate) fn cli_help() -> &'static str { if ui_german() { CLI_HELP } else { CLI_HELP_EN } }

#[derive(Default)]
pub(crate) struct CliArgs { pub(crate) help: bool, pub(crate) version: bool, pub(crate) launch: Option<String>, pub(crate) show: Option<String>, pub(crate) import: Vec<String>, pub(crate) dir: Option<String>, pub(crate) error: Option<String> }

pub(crate) fn parse_cli(args: &[String]) -> CliArgs {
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
pub(crate) fn print_console(text: &str) {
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

pub(crate) static PENDING_CLI: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());

/// Merkt sich Befehle aus der Kommandozeile für die Oberfläche (Import, Anzeigen, Starten).
pub(crate) fn queue_cli(app: &tauri::AppHandle, cli: CliArgs, base: Option<&str>) {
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
pub(crate) fn take_cli_actions() -> Vec<(String, String)> {
    PENDING_CLI.lock().map(|mut pending| std::mem::take(&mut *pending)).unwrap_or_default()
}
