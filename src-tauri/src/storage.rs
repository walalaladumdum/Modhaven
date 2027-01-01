//! Speicherort und gemeinsamer Ordner.

use crate::*;

/// Gemeinsamer Ordner fuer libraries, assets und versions aller Instanzen
/// (neben dem Ordner "instances", also z. B. F:\Modhaven\shared).
pub(crate) fn shared_minecraft_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let instances = instances_root(app)?;
    let parent = instances.parent().ok_or_else(|| "Ungültiger Speicherort.".to_string())?;
    Ok(strip_verbatim_prefix(parent.join("shared")))
}

/// Verschiebt bereits heruntergeladene Dateien aus dem alten Instanz-Ordner in den
/// gemeinsamen Ordner. Doppelte Dateien (gleiche Größe) werden aus der Instanz entfernt.
pub(crate) fn adopt_into_shared_dir(app: &tauri::AppHandle, instance_mc: &Path, shared: &Path) {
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

#[tauri::command]
pub(crate) fn get_storage_location(app: tauri::AppHandle) -> Result<String, String> {
    let root = match settings_text(&app, "storageRoot") { Some(root) => root, None => data_dir(&app)?.to_string_lossy().to_string() };
    Ok(root.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with("UNC\\")).map(str::to_string).unwrap_or(root))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct StorageCandidate { pub(crate) path: String, pub(crate) instance_count: usize }

pub(crate) fn load_storage_instances(directory: &Path) -> Vec<InstanceInfo> {
    let Ok(entries) = fs::read_dir(directory) else { return Vec::new(); };
    entries.flatten().filter_map(|entry| {
        let manifest = entry.path().join("modhaven-instance.json");
        let mut info: InstanceInfo = serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
        info.path = entry.path().to_string_lossy().to_string();
        if !info.java_path.is_empty() && inspect_java(Path::new(&info.java_path)).is_none_or(|(_, major)| major < required_java(&info.version)) { info.java_path.clear(); }
        Some(info)
    }).collect()
}

pub(crate) fn scan_storage_tree(path: &Path, depth: usize, visited: &mut usize, found: &mut Vec<StorageCandidate>) {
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

/// Alle Instanzen, die im aktuellen Speicherort liegen; die Oberfläche ergänzt damit fehlende Einträge.
#[tauri::command]
pub(crate) async fn list_stored_instances(app: tauri::AppHandle) -> Result<Vec<InstanceInfo>, String> {
    let root = instances_root(&app)?;
    tauri::async_runtime::spawn_blocking(move || load_storage_instances(&root)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) fn scan_storage_folders(search_path: String) -> Result<Vec<StorageCandidate>, String> {
    let path = PathBuf::from(search_path.trim());
    if !path.is_dir() { return Err("Bitte wähle einen vorhandenen Ordner oder ein eingehängtes Laufwerk.".into()); }
    let mut found = Vec::new(); let mut visited = 0;
    scan_storage_tree(&path, 0, &mut visited, &mut found);
    found.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(found)
}

#[tauri::command]
pub(crate) fn set_storage_location(app: tauri::AppHandle, location: String) -> Result<Vec<InstanceInfo>, String> {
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
