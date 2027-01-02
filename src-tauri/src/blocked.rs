//! CurseForge-Mods ohne API-Download (manuell nötig).

use crate::*;

/// Installiert Minecraft-Dateien und Modloader im Hintergrund, ohne zu starten.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct BlockedMod { pub(crate) project_id: String, pub(crate) file_id: String, pub(crate) name: String, pub(crate) file_name: String, pub(crate) url: String, pub(crate) present: bool, pub(crate) fingerprint: u64, pub(crate) other_version: bool, pub(crate) kind: String }

pub(crate) fn read_blocked_mods(app: &tauri::AppHandle, instance_id: &str) -> Result<Vec<BlockedMod>, String> {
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
pub(crate) async fn get_blocked_mods(app: tauri::AppHandle, instance_id: String) -> Result<Vec<BlockedMod>, String> {
    tauri::async_runtime::spawn_blocking(move || read_blocked_mods(&app, &instance_id)).await.map_err(|e| e.to_string())?
}

/// Sucht gesperrte Mods im Downloads-Ordner (per Name, Fingerabdruck oder CurseForge-Abfrage)
/// und kopiert sie in den mods-Ordner der Instanz.
#[tauri::command]
pub(crate) async fn collect_blocked_mods(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Vec<BlockedMod>, String> {
    use std::collections::HashMap;
    static LOOKUP: OnceLock<Mutex<HashMap<u32, Option<(u64, u64, String)>>>> = OnceLock::new();
    let lookup = LOOKUP.get_or_init(|| Mutex::new(HashMap::new()));
    let list = read_blocked_mods(&app, &instance_id)?;
    if list.iter().all(|m| m.present) { return Ok(list); }
    let base = instance_path(&app, &instance_id)?;
    let mods_dir = base.join(".minecraft").join("mods");
    fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let Ok(downloads) = app.path().download_dir() else { log_info(&app, "Gesperrte Mods: Downloads-Ordner nicht ermittelbar."); return Ok(list); };
    static DIR_LOGGED: OnceLock<()> = OnceLock::new();
    if DIR_LOGGED.set(()).is_ok() { log_info(&app, format!("Gesperrte Mods: suche im Downloads-Ordner {}.", downloads.display())); }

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
            if meta.len() == 0 { continue; }
            // Neue Dateien werden per Fingerabdruck geprüft; ältere (z. B. aus einem anderen Ordner hierher kopiert, mit altem
            // Änderungsdatum) kommen ohne Fingerabdruck (0) trotzdem in Frage und werden nur über den Dateinamen gefunden.
            // Nicht lesbare Dateien (Fingerabdruck 0) bleiben über den Dateinamen findbar.
            let fingerprint = if recent { jar_fingerprint_cached(&path).unwrap_or(0) } else { 0 };
            out.push((name, path, fingerprint));
        }
        out
    }).await.map_err(|e| e.to_string())?;
    if candidates.is_empty() {
        static EMPTY_LOGGED: OnceLock<()> = OnceLock::new();
        if EMPTY_LOGGED.set(()).is_ok() { log_info(&app, "Gesperrte Mods: keine passenden .jar/.zip-Dateien (nicht leer) im Downloads-Ordner."); }
        return Ok(list);
    }

    let key = curseforge_key.trim().to_string();
    if !key.is_empty() {
        let unseen: Vec<u32> = {
            let cache = lookup.lock().map_err(|e| e.to_string())?;
            candidates.iter().map(|c| c.2).filter(|fp| *fp != 0 && !cache.contains_key(fp)).collect()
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
        let Some((candidate, target_name)) = found else {
            // Diagnose (nur bei Änderung ins Log): warum wurde diese Mod im Downloads-Ordner nicht gefunden?
            static LAST: OnceLock<Mutex<String>> = OnceLock::new();
            let same_name = candidates.iter().any(|c| c.0.to_lowercase() == wanted);
            let same_hash = item.fingerprint != 0 && candidates.iter().any(|c| c.2 == item.fingerprint as u32);
            let summary = format!("Gesperrte Mod nicht gefunden: {} (erwartet: \"{}\", Fingerabdruck {}); Dateien im Downloads-Ordner: {}, Name gleich: {}, Fingerabdruck gleich: {}", item.name, item.file_name, item.fingerprint, candidates.len(), if same_name { "ja" } else { "nein" }, if same_hash { "ja" } else { "nein" });
            // Bei sehr großen Dateien den berechneten Wert mitschreiben (0 = nicht berechnet, Datei älter als 7 Tage oder nicht lesbar).
            let large: String = candidates.iter().filter(|c| c.1.metadata().is_ok_and(|m| m.len() > 150 * 1024 * 1024)).map(|c| format!("; große Datei \"{}\": Fingerabdruck {}", c.0, c.2)).collect();
            let summary = summary + &large;
            if let Ok(mut last) = LAST.get_or_init(|| Mutex::new(String::new())).lock() {
                if !last.contains(&summary) { last.push_str(&summary); last.push('\n'); log_info(&app, summary); }
            }
            continue;
        };
        if target_name.is_empty() || target_name.contains(['/', '\\']) { log_info(&app, format!("Gesperrte Mod {}: ungültiger Zieldateiname \"{target_name}\".", item.name)); continue; }
        let target_dir = content_dir(&base, &item.kind);
        let _ = fs::create_dir_all(&target_dir);
        let target_path = target_dir.join(&target_name);
        match store_blocked_file(&app, &item.project_id, &item.file_id, &candidate.1, &target_path, &target_name) {
            Ok(copied) => {
                log_info(&app, format!("Gesperrte Mod {} aus {} übernommen.", item.name, candidate.1.display()));
                // Die Datei wird verschoben, nicht nur kopiert: Das Original im Downloads-Ordner wird erst gelöscht, wenn die Kopie vollständig ist.
                if fs::metadata(&target_path).map(|m| m.len() == copied).unwrap_or(false) {
                    match fs::remove_file(&candidate.1) {
                        Ok(()) => log_info(&app, format!("Original aus dem Downloads-Ordner entfernt: {}", candidate.1.display())),
                        Err(error) => log_info(&app, format!("Original im Downloads-Ordner konnte nicht entfernt werden ({}): {error}", candidate.1.display())),
                    }
                }
                updates.push((item.project_id.clone(), item.file_id.clone(), target_name));
            }
            Err(error) => log_info(&app, format!("Gesperrte Mod {}: Kopieren aus {} fehlgeschlagen ({error}).", item.name, candidate.1.display())),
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

/// Legt die heruntergeladene Datei im gemeinsamen Mod-Zwischenspeicher ab (Schlüssel `cf-<Projekt>-<Datei>`, wie bei normal geladenen
/// CurseForge-Mods) und verknüpft sie von dort in die Instanz (Hardlink, sonst Kopie). So findet jede spätere Installation derselben
/// Mod sie automatisch, und sie gilt dort nicht mehr als gesperrt. Gibt die Größe der Quelldatei zurück.
fn store_blocked_file(app: &tauri::AppHandle, project_id: &str, file_id: &str, source: &Path, target: &Path, target_name: &str) -> Result<u64, String> {
    let length = fs::metadata(source).map_err(|e| e.to_string())?.len();
    let cache = shared_minecraft_dir(app).ok().map(|d| d.join("mod-cache"));
    let key = format!("cf-{project_id}-{file_id}");
    if let (Some(dir), false) = (cache.as_deref(), project_id.is_empty() || file_id.is_empty()) {
        if cached_mod_path(Some(dir), &key).is_none() && fs::create_dir_all(dir).is_ok() {
            let part = dir.join(format!("{}.part", cache_key(&key)));
            let cached = dir.join(format!("{}.jar", cache_key(&key)));
            if fs::copy(source, &part).is_ok() && fs::metadata(&part).map(|m| m.len() == length).unwrap_or(false) && fs::rename(&part, &cached).is_ok() {
                let _ = fs::write(dir.join(format!("{}.name", cache_key(&key))), target_name);
            } else { let _ = fs::remove_file(&part); }
        }
        if let Some(cached) = cached_mod_path(Some(dir), &key) {
            if link_or_copy(&cached, target).is_ok() { return Ok(length); }
        }
    }
    fs::copy(source, target).map_err(|e| e.to_string())
}

pub(crate) fn curseforge_download_error(status: reqwest::StatusCode, item: &str) -> String {
    match status.as_u16() {
        403 => format!("CurseForge verweigert den Download von {item} (403). Prüfe deinen API-Key; möglicherweise ist dieser Inhalt für Drittanbieter-Launcher gesperrt. Modhaven umgeht solche Sperren nicht."),
        404 => format!("Die CurseForge-Datei für {item} ist nicht verfügbar (404). Sie wurde möglicherweise entfernt oder ist nicht mehr herunterladbar."),
        code => format!("CurseForge-Download für {item} fehlgeschlagen (HTTP {code})."),
    }
}

pub(crate) fn check_curseforge_file_available(file: &Value, item: &str) -> Result<(), String> {
    if file.get("isAvailable").and_then(Value::as_bool) == Some(false) {
        return Err(format!("CurseForge markiert {item} als nicht verfügbar. Modhaven lädt die Datei nicht über Umwege herunter."));
    }
    Ok(())
}
