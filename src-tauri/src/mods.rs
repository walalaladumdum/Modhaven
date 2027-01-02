//! Mods einer Instanz erkennen, auflisten, ein-/ausschalten.

use crate::*;

/// Leerraum-Bytes zählen beim CurseForge-Fingerabdruck nicht mit.
fn is_fingerprint_byte(byte: &u8) -> bool { !matches!(byte, 9 | 10 | 13 | 32) }

const MURMUR_M: u32 = 0x5bd1_e995;

/// CurseForge-Fingerabdruck: MurmurHash2 (Seed 1) in Stücken; die Länge ohne Leerraum-Bytes muss vorab bekannt sein.
struct Fingerprint { h: u32, word: [u8; 4], filled: usize }

impl Fingerprint {
    fn new(filtered_len: u64) -> Self { Fingerprint { h: 1 ^ (filtered_len as u32), word: [0; 4], filled: 0 } }

    fn update(&mut self, data: &[u8]) {
        for &byte in data.iter().filter(|b| is_fingerprint_byte(b)) {
            self.word[self.filled] = byte;
            self.filled += 1;
            if self.filled < 4 { continue; }
            let mut k = u32::from_le_bytes(self.word);
            k = k.wrapping_mul(MURMUR_M);
            k ^= k >> 24;
            k = k.wrapping_mul(MURMUR_M);
            self.h = self.h.wrapping_mul(MURMUR_M);
            self.h ^= k;
            self.filled = 0;
        }
    }

    fn finish(self) -> u32 {
        let mut h = self.h;
        if self.filled > 0 {
            for index in (0..self.filled).rev() { h ^= (self.word[index] as u32) << (8 * index); }
            h = h.wrapping_mul(MURMUR_M);
        }
        h ^= h >> 13;
        h = h.wrapping_mul(MURMUR_M);
        h ^ (h >> 15)
    }
}

/// Liest die Datei blockweise, damit auch sehr große Dateien nicht ganz im Speicher landen.
fn read_blocks(path: &Path, mut each: impl FnMut(&[u8])) -> Option<()> {
    use std::io::Read;
    let mut file = fs::File::open(path).ok()?;
    let mut buffer = vec![0u8; 256 * 1024];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Some(()),
            Ok(count) => each(&buffer[..count]),
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return None,
        }
    }
}

/// Zwei Durchläufe: erst die Länge ohne Leerraum-Bytes zählen, dann den Hash bilden.
fn file_fingerprint(path: &Path) -> Option<u32> {
    let mut length = 0u64;
    read_blocks(path, |block| length += block.iter().filter(|b| is_fingerprint_byte(b)).count() as u64)?;
    let mut hash = Fingerprint::new(length);
    read_blocks(path, |block| hash.update(block))?;
    Some(hash.finish())
}

pub(crate) fn jar_fingerprint_cached(path: &Path) -> Option<u32> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<(PathBuf, u64), u32>>> = OnceLock::new();
    let meta = path.metadata().ok()?;
    if meta.len() == 0 { return None; }
    let key = (path.to_path_buf(), meta.len());
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(&key).copied()) { return Some(found); }
    let value = file_fingerprint(path)?;
    if let Ok(mut c) = cache.lock() { c.insert(key, value); }
    Some(value)
}

pub(crate) fn is_numeric_mod_name(name: &str) -> bool {
    let stem = name.trim_end_matches(".jar");
    let mut parts = stem.split('-');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(a), Some(b), None) => !a.is_empty() && !b.is_empty() && a.bytes().all(|c| c.is_ascii_digit()) && b.bytes().all(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// Erkennt Mods einer Instanz anhand ihres Inhalts (Modrinth: SHA-1, CurseForge: Fingerabdruck).
#[tauri::command]
pub(crate) async fn identify_instance_mods(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<usize, String> {
    use std::collections::{HashMap, HashSet};
    let base = instance_path(&app, &instance_id)?;
    let root = base.join(".minecraft").join("mods");
    let manifest = base.join("modhaven-instance.json");
    let info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let known: HashSet<String> = info.mods.iter().filter(|m| m.kind == "mod" && m.source != "Lokale Datei").map(|m| m.file_name.clone()).collect();
    let scan_root = root.clone();
    let files: Vec<(String, bool, String, u32)> = tauri::async_runtime::spawn_blocking(move || {
        let mut out = Vec::new();
        let Ok(entries) = fs::read_dir(&scan_root) else { return out; };
        for entry in entries.flatten() {
            if !entry.file_type().map(|t| t.is_file()).unwrap_or(false) { continue; }
            let disk = entry.file_name().to_string_lossy().to_string();
            let disabled = disk.to_ascii_lowercase().ends_with(".jar.disabled");
            let canonical = if disabled { disk[..disk.len() - 9].to_string() } else { disk.clone() };
            if !canonical.to_ascii_lowercase().ends_with(".jar") || known.contains(&canonical) { continue; }
            let sha1 = mc_launcher_core::io::hash::sha1_file(entry.path()).unwrap_or_default();
            let fingerprint = file_fingerprint(&entry.path()).unwrap_or(0);
            out.push((canonical, disabled, sha1, fingerprint));
        }
        out
    }).await.map_err(|e| e.to_string())?;
    if files.is_empty() { return Ok(0); }

    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (mod identification)").build().map_err(|e| e.to_string())?;
    let mut found: Vec<InstalledMod> = Vec::new();
    let mut matched: HashSet<String> = HashSet::new();

    // CurseForge: Dateien, die nur ProjektID-DateiID heißen (ältere Installationen)
    let early_key = curseforge_key.trim().to_string();
    if !early_key.is_empty() {
        let numeric: Vec<(&(String, bool, String, u32), u64, u64)> = files.iter().filter(|f| is_numeric_mod_name(&f.0)).filter_map(|f| {
            let (a, b) = f.0.trim_end_matches(".jar").split_once('-')?;
            Some((f, a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))
        }).collect();
        if !numeric.is_empty() {
            let mut file_map: HashMap<u64, Value> = HashMap::new();
            let file_ids: Vec<u64> = numeric.iter().map(|n| n.2).collect();
            for chunk in file_ids.chunks(100) {
                if let Ok(r) = client.post("https://api.curseforge.com/v1/mods/files").header("x-api-key", &early_key).json(&serde_json::json!({ "fileIds": chunk })).send().await {
                    if let Ok(v) = r.json::<Value>().await {
                        for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                            if let Some(id) = item.get("id").and_then(Value::as_u64) { file_map.insert(id, item); }
                        }
                    }
                }
            }
            let mut mod_map: HashMap<u64, Value> = HashMap::new();
            let project_ids: Vec<u64> = numeric.iter().map(|n| n.1).collect::<HashSet<_>>().into_iter().collect();
            for chunk in project_ids.chunks(100) {
                if let Ok(r) = client.post("https://api.curseforge.com/v1/mods").header("x-api-key", &early_key).json(&serde_json::json!({ "modIds": chunk })).send().await {
                    if let Ok(v) = r.json::<Value>().await {
                        for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                            if let Some(id) = item.get("id").and_then(Value::as_u64) { mod_map.insert(id, item); }
                        }
                    }
                }
            }
            for (f, project_id, file_id) in numeric {
                let Some(file) = file_map.get(&file_id) else { continue; };
                let real_name = text(file, "fileName");
                let mut final_name = f.0.clone();
                if real_name.to_ascii_lowercase().ends_with(".jar") && !real_name.contains(['/', '\\']) {
                    let suffix = if f.1 { ".disabled" } else { "" };
                    let target = root.join(format!("{real_name}{suffix}"));
                    if !target.exists() && fs::rename(root.join(format!("{}{suffix}", f.0)), &target).is_ok() { final_name = real_name.clone(); }
                }
                let data = mod_map.get(&project_id).cloned().unwrap_or(Value::Null);
                let title = text(&data, "name");
                found.push(InstalledMod {
                    kind: "mod".into(), source: "CurseForge".into(), id: project_id.to_string(),
                    title: if title.is_empty() { final_name.trim_end_matches(".jar").to_string() } else { title },
                    file_name: final_name,
                    url: text(data.get("links").unwrap_or(&Value::Null), "websiteUrl"),
                    version_id: file_id.to_string(), version_label: real_name,
                    icon: text(data.get("logo").unwrap_or(&Value::Null), "thumbnailUrl"), enabled: !f.1,
                });
                matched.insert(f.0.clone());
            }
        }
    }

    // Modrinth
    let hashes: Vec<&str> = files.iter().filter(|f| !f.2.is_empty()).map(|f| f.2.as_str()).collect();
    if let Ok(resp) = client.post("https://api.modrinth.com/v2/version_files").json(&serde_json::json!({ "hashes": hashes, "algorithm": "sha1" })).send().await {
        if let Ok(map) = resp.json::<Value>().await {
            if let Some(obj) = map.as_object() {
                let ids: Vec<String> = obj.values().map(|v| text(v, "project_id")).filter(|s| !s.is_empty()).collect::<HashSet<_>>().into_iter().collect();
                let mut projects: HashMap<String, Value> = HashMap::new();
                if !ids.is_empty() {
                    if let Ok(r) = client.get("https://api.modrinth.com/v2/projects").query(&[("ids", serde_json::to_string(&ids).unwrap_or_default())]).send().await {
                        if let Ok(Value::Array(list)) = r.json::<Value>().await { for p in list { projects.insert(text(&p, "id"), p); } }
                    }
                }
                for (canonical, disabled, sha1, _) in &files {
                    let Some(version) = obj.get(sha1) else { continue; };
                    let project_id = text(version, "project_id");
                    let project = projects.get(&project_id).cloned().unwrap_or(Value::Null);
                    let title = text(&project, "title");
                    let slug = text(&project, "slug");
                    found.push(InstalledMod {
                        kind: "mod".into(), source: "Modrinth".into(), id: project_id,
                        title: if title.is_empty() { canonical.trim_end_matches(".jar").to_string() } else { title },
                        file_name: canonical.clone(),
                        url: if slug.is_empty() { String::new() } else { format!("https://modrinth.com/mod/{slug}") },
                        version_id: text(version, "id"), version_label: text(version, "version_number"),
                        icon: text(&project, "icon_url"), enabled: !*disabled,
                    });
                    matched.insert(canonical.clone());
                }
            }
        }
    }

    // CurseForge (Fingerabdruck)
    let key = curseforge_key.trim().to_string();
    let rest: Vec<&(String, bool, String, u32)> = files.iter().filter(|f| !matched.contains(&f.0)).collect();
    if !key.is_empty() && !rest.is_empty() {
        let fingerprints: Vec<u32> = rest.iter().map(|f| f.3).collect();
        if let Ok(resp) = client.post("https://api.curseforge.com/v1/fingerprints/432").header("x-api-key", &key).json(&serde_json::json!({ "fingerprints": fingerprints })).send().await {
            if let Ok(value) = resp.json::<Value>().await {
                let matches = value.get("data").and_then(|d| d.get("exactMatches")).and_then(Value::as_array).cloned().unwrap_or_default();
                let mut by_fingerprint: HashMap<u64, (u64, Value)> = HashMap::new();
                for m in &matches {
                    let file = m.get("file").cloned().unwrap_or(Value::Null);
                    if let (Some(fp), Some(mod_id)) = (file.get("fileFingerprint").and_then(Value::as_u64), m.get("id").and_then(Value::as_u64)) { by_fingerprint.insert(fp, (mod_id, file)); }
                }
                let mod_ids: Vec<u64> = by_fingerprint.values().map(|(id, _)| *id).collect::<HashSet<_>>().into_iter().collect();
                let mut mods: HashMap<u64, Value> = HashMap::new();
                if !mod_ids.is_empty() {
                    if let Ok(r) = client.post("https://api.curseforge.com/v1/mods").header("x-api-key", &key).json(&serde_json::json!({ "modIds": mod_ids })).send().await {
                        if let Ok(v) = r.json::<Value>().await {
                            for item in v.get("data").and_then(Value::as_array).cloned().unwrap_or_default() {
                                if let Some(id) = item.get("id").and_then(Value::as_u64) { mods.insert(id, item); }
                            }
                        }
                    }
                }
                for (canonical, disabled, _, fingerprint) in rest {
                    let Some((mod_id, file)) = by_fingerprint.get(&(*fingerprint as u64)) else { continue; };
                    let real_name = text(file, "fileName");
                    let mut final_name = canonical.clone();
                    if is_numeric_mod_name(canonical) && real_name.to_ascii_lowercase().ends_with(".jar") && !real_name.contains(['/', '\\']) {
                        let suffix = if *disabled { ".disabled" } else { "" };
                        let target = root.join(format!("{real_name}{suffix}"));
                        if !target.exists() && fs::rename(root.join(format!("{canonical}{suffix}")), &target).is_ok() { final_name = real_name.clone(); }
                    }
                    let data = mods.get(mod_id).cloned().unwrap_or(Value::Null);
                    let title = text(&data, "name");
                    found.push(InstalledMod {
                        kind: "mod".into(), source: "CurseForge".into(), id: mod_id.to_string(),
                        title: if title.is_empty() { final_name.trim_end_matches(".jar").to_string() } else { title },
                        file_name: final_name,
                        url: text(data.get("links").unwrap_or(&Value::Null), "websiteUrl"),
                        version_id: file.get("id").and_then(Value::as_u64).map(|v| v.to_string()).unwrap_or_default(),
                        version_label: real_name,
                        icon: text(data.get("logo").unwrap_or(&Value::Null), "thumbnailUrl"), enabled: !*disabled,
                    });
                }
            }
        }
    }

    if found.is_empty() { return Ok(0); }
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let names: HashSet<String> = found.iter().map(|m| m.file_name.clone()).collect();
    let old_numeric: HashSet<String> = files.iter().map(|f| f.0.clone()).collect();
    info.mods.retain(|m| !(m.kind == "mod" && (names.contains(&m.file_name) || old_numeric.contains(&m.file_name) && m.source == "Lokale Datei")));
    let count = found.len();
    info.mods.extend(found);
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(count)
}

#[tauri::command]
pub(crate) async fn list_instance_mods(app: tauri::AppHandle, instance_id: String) -> Result<Vec<InstalledMod>, String> {
    tauri::async_runtime::spawn_blocking(move || list_instance_mods_blocking(app, instance_id)).await.map_err(|e| e.to_string())?
}

pub(crate) fn list_instance_mods_blocking(app: tauri::AppHandle, instance_id: String) -> Result<Vec<InstalledMod>, String> {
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
pub(crate) fn set_mod_enabled(app: tauri::AppHandle, instance_id: String, file_name: String, enabled: bool) -> Result<(), String> {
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
pub(crate) fn remove_mod(app: tauri::AppHandle, instance_id: String, file_name: String, kind: String) -> Result<(), String> {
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
