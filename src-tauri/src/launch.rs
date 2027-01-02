//! Spielstart, laufende Prozesse, Fortschritt.

use crate::*;

#[tauri::command]
pub(crate) async fn launch_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch_instance_blocking(app,&instance_id)).await.map_err(|e|e.to_string())?
}

/// Verhindert, dass zwei gleichzeitig startende Instanzen dieselben Dateien parallel laden.
pub(crate) fn install_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

/// Forge-Versionen heißen auf dem Maven-Server "<Minecraft>-<Forge>", z. B. "1.20.1-47.4.28".
/// Importierte Instanzen speichern oft nur "47.4.28".
pub(crate) fn normalize_forge_version(minecraft: &str, version: &str) -> String {
    let version = version.trim();
    if version.starts_with(&format!("{minecraft}-")) { version.to_string() } else { format!("{minecraft}-{version}") }
}

pub(crate) fn running_instances() -> &'static Mutex<HashSet<String>> {
    static RUNNING: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    RUNNING.get_or_init(|| Mutex::new(HashSet::new()))
}

/// Prozess-IDs der laufenden Minecraft-Instanzen (zum Beenden hängender Spiele).
pub(crate) fn instance_pids() -> &'static Mutex<std::collections::HashMap<String, u32>> {
    static PIDS: OnceLock<Mutex<std::collections::HashMap<String, u32>>> = OnceLock::new();
    PIDS.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

/// Beendet eine laufende (z. B. hängende) Instanz sofort samt Unterprozessen.
#[tauri::command]
pub(crate) fn stop_instance(app: tauri::AppHandle, instance_id: String, force: bool) -> Result<(), String> {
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
pub(crate) fn emit_launch_state(app: &tauri::AppHandle, id: &str, state: &str, message: &str, percent: Option<u8>) {
    let _ = app.emit("instance-launch-state", serde_json::json!({
        "instanceId": id, "state": state, "message": message, "percent": percent
    }));
}

/// Übersetzt Download-Fortschritt des Launcher-Kerns in Statusmeldungen.
pub(crate) fn launch_progress_reporter(app: tauri::AppHandle, id: String, title: &'static str) -> impl FnMut(mc_launcher_core::progress::ProgressEvent) {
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

pub(crate) fn prepare_instance_blocking(app: tauri::AppHandle, id: &str) -> Result<(), String> {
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
pub(crate) async fn prepare_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || prepare_instance_blocking(app, &instance_id)).await.map_err(|e| e.to_string())?
}

pub(crate) fn launch_instance_blocking(app: tauri::AppHandle, id: &str) -> Result<(), String> {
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

pub(crate) fn launch_instance_inner(app:tauri::AppHandle,id:&str,prepare_only:bool)->Result<(),String>{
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
    let instance_settings = LaunchSettings { pre_command: info.pre_command.clone(), post_command: info.post_command.clone(), wrapper_command: info.wrapper_command.clone(), environment_variables: info.environment_variables.clone(), hide_window_when_game_runs: false, java_args: info.java_args.clone(), mangohud: info.mangohud, gamemode: info.gamemode };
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
            Err(_) => 'resolve: {
                // Java 8: erst ein aktuelles Eclipse Temurin 8 (Mojangs Laufzeit ist Update 51 von 2015), bei Fehlern Mojangs Laufzeit.
                if java_major == 8 {
                    let managed_root = shared_dir.parent().map(Path::to_path_buf).unwrap_or_else(|| shared_dir.clone());
                    if let Some(path) = find_managed_java8(&managed_root) {
                        log_info(&app, format!("Verwaltetes Java 8 (Temurin) gefunden: {}", path.display()));
                        break 'resolve path;
                    }
                    emit_launch_state(&app, id, "starting", "Schritt 3/5: Java 8 wird heruntergeladen (kann einige Minuten dauern) …", None);
                    log_info(&app, "Kein Java 8 gefunden – lade aktuelles Eclipse Temurin 8 von Adoptium …");
                    match install_managed_java8(&managed_root) {
                        Ok(path) => { log_info(&app, format!("Temurin 8 installiert: {}", path.display())); break 'resolve path; }
                        Err(e) => log_info(&app, format!("Temurin 8 nicht verfügbar ({e}) – verwende Mojangs Java-Laufzeit.")),
                    }
                }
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
    let mut wrapper_parts = parse_wrapper_command(wrapper)?;
    let mangohud = cfg!(target_os = "linux") && (global_settings.mangohud || instance_settings.mangohud);
    let gamemode = cfg!(target_os = "linux") && (global_settings.gamemode || instance_settings.gamemode);
    let mut mangohud_active = false;
    // Reihenfolge: gamemoderun mangohud <eigener Wrapper> java …
    for (wanted, program) in [(mangohud, "mangohud"), (gamemode, "gamemoderun")] {
        if !wanted { continue; }
        let Some(path) = find_program(program) else { log_info(&app, format!("{program} ist eingeschaltet, aber nicht installiert. Minecraft startet ohne.")); continue; };
        if program == "mangohud" { mangohud_active = true; }
        if !wrapper_parts.iter().any(|part| part == program || part.ends_with(&format!("/{program}"))) { wrapper_parts.insert(0, path.to_string_lossy().into_owned()); }
    }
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
    if mangohud_active { process.env("MANGOHUD", "1"); }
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

fn find_program(name: &str) -> Option<PathBuf> {
    std::env::var_os("PATH").and_then(|paths| std::env::split_paths(&paths).map(|dir| dir.join(name)).find(|path| path.is_file()))
}

#[derive(Serialize)]
pub(crate) struct LinuxTools { linux: bool, mangohud: bool, gamemode: bool }

/// Welche Start-Helfer die Oberfläche anbieten kann.
#[tauri::command]
pub(crate) fn get_linux_tools() -> LinuxTools {
    let linux = cfg!(target_os = "linux");
    LinuxTools { linux, mangohud: linux && find_program("mangohud").is_some(), gamemode: linux && find_program("gamemoderun").is_some() }
}

pub(crate) fn apply_display_preferences(options_path: &Path, mode: &str, width: u32, height: u32) -> Result<(), String> {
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

pub(crate) fn parse_wrapper_command(input: &str) -> Result<Vec<String>, String> {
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

pub(crate) fn run_shell_hook(script: &str, label: &str, working_dir: &Path, environment: &BTreeMap<String, String>, exit_code: Option<i32>) -> Result<(), String> {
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
