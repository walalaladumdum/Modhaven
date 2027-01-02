//! Instanzen anlegen, ändern, löschen; Verknüpfungen.

use crate::*;

#[cfg(windows)]
pub(crate) fn write_shortcut(desktop: &Path, safe_name: &str, exe: &Path, instance_id: &str) -> Result<PathBuf, String> {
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
pub(crate) fn write_shortcut(desktop: &Path, safe_name: &str, exe: &Path, instance_id: &str) -> Result<PathBuf, String> {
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
pub(crate) fn write_shortcut(_desktop: &Path, _safe_name: &str, _exe: &Path, _instance_id: &str) -> Result<PathBuf, String> {
    Err("Verknüpfungen werden auf diesem System noch nicht unterstützt.".into())
}

/// Legt auf dem Desktop eine Verknüpfung an, die die Instanz direkt startet (modhaven --launch ID).
#[tauri::command]
pub(crate) fn create_instance_shortcut(app: tauri::AppHandle, instance_id: String, instance_name: String) -> Result<String, String> {
    let desktop = app.path().desktop_dir().map_err(|e| e.to_string())?;
    fs::create_dir_all(&desktop).map_err(|e| e.to_string())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let cleaned: String = instance_name.chars().map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.') { c } else { '_' }).collect();
    let safe_name = if cleaned.trim().is_empty() { "Instanz".to_string() } else { cleaned.trim().to_string() };
    let path = write_shortcut(&desktop, &safe_name, &exe, &instance_id)?;
    Ok(strip_verbatim_prefix(path).to_string_lossy().to_string())
}

/// Belegter Speicherplatz einer Instanz (ohne den gemeinsamen Ordner).
#[tauri::command]
pub(crate) async fn get_instance_size(app: tauri::AppHandle, instance_id: String) -> Result<u64, String> {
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
pub(crate) async fn delete_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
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

pub(crate) fn count_jars(dir: &Path) -> u32 {
    fs::read_dir(dir).map(|entries| entries.flatten().filter(|entry| {
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        name.ends_with(".jar") || name.ends_with(".jar.disabled")
    }).count() as u32).unwrap_or(0)
}

/// Öffnet den Spielordner (.minecraft) einer Instanz im Dateimanager.
#[tauri::command]
pub(crate) fn open_instance_folder(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let base = instance_path(&app, &instance_id)?;
    let folder = base.join(".minecraft");
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    app.opener().open_path(folder.to_string_lossy().to_string(), None::<&str>).map_err(|e| format!("Ordner konnte nicht geöffnet werden: {e}"))
}

#[tauri::command]
pub(crate) fn create_instance(app: tauri::AppHandle, name: String, version: String, loader: String, loader_version: String) -> Result<InstanceInfo, String> {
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
    let info = InstanceInfo { id, name: clean_name.to_string(), version, loader, loader_version, project_id: String::new(), pack_version_id: String::new(), pack_version_label: String::new(), pack_source: String::new(), java_path: String::new(), min_memory_mb: default_min_memory(), max_memory_mb: default_max_memory(), auto_memory: true, author_memory_mb: None, source: "Eigenes Modpack".into(), path: path.to_string_lossy().to_string(), mods: Vec::new(), icon: String::new(), pre_command: String::new(), post_command: String::new(), wrapper_command: String::new(), mangohud: false, gamemode: false, java_args: String::new(), sync_options: false, environment_variables: BTreeMap::new(), display_mode: "default".into(), window_width: default_window_width(), window_height: default_window_height(), play_time_seconds: 0 };
    let json = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(path.join("modhaven-instance.json"), json).map_err(|e| e.to_string())?;
    fs::write(path.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\n", info.version, info.loader)).map_err(|e| e.to_string())?;
    Ok(info)
}

#[tauri::command]
pub(crate) fn rename_instance(app: tauri::AppHandle, instance_id: String, name: String, rename_folder: bool) -> Result<InstanceInfo, String> {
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
pub(crate) fn save_instance_settings(app: tauri::AppHandle, instance_id: String, java_path: String, min_memory_mb: u32, max_memory_mb: u32, auto_memory: bool, pre_command: String, post_command: String, wrapper_command: String, java_args: String, environment_variables: BTreeMap<String, String>, display_mode: String, window_width: u32, window_height: u32, sync_options: bool, mangohud: bool, gamemode: bool) -> Result<InstanceInfo, String> {
    if !(512..=32768).contains(&min_memory_mb) || !(1024..=65536).contains(&max_memory_mb) || min_memory_mb > max_memory_mb {
        return Err("Der Arbeitsspeicher muss zwischen 512 MB und 32 GB (Minimum) sowie 1 und 64 GB (Maximum) liegen; das Minimum darf nicht größer als das Maximum sein.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let launch_settings = LaunchSettings { pre_command: pre_command.clone(), post_command: post_command.clone(), wrapper_command: wrapper_command.clone(), environment_variables: environment_variables.clone(), hide_window_when_game_runs: false, java_args: java_args.clone(), mangohud, gamemode };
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
    info.mangohud = mangohud;
    info.gamemode = gamemode;
    info.environment_variables = environment_variables;
    info.display_mode = display_mode;
    info.window_width = window_width;
    info.window_height = window_height;
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(info)
}

pub(crate) fn encode_base64(bytes: &[u8]) -> String {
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
pub(crate) fn set_instance_icon(app: tauri::AppHandle, instance_id: String, image_path: String) -> Result<InstanceInfo,String> {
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
