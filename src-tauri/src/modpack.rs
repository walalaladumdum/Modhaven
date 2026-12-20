//! Modpack-Installation und Update-Prüfung.

use crate::*;

/// Liest, mit welchem Modpack eine Instanz der CurseForge- oder Modrinth-App verknüpft ist (falls vermerkt).
pub(crate) fn read_pack_link(dir: &Path) -> Option<(String, String, String)> {
    let number = |value: Option<&Value>| value.and_then(|v| v.as_u64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).filter(|n| *n > 0);
    if let Ok(bytes) = fs::read(dir.join("minecraftinstance.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let modpack = value.get("installedModpack");
            let project = number(modpack.and_then(|m| m.get("addonID"))).or_else(|| number(value.get("projectID")));
            let file = number(modpack.and_then(|m| m.get("installedFile")).and_then(|f| f.get("id"))).or_else(|| number(value.get("fileID")));
            if let (Some(project), Some(file)) = (project, file) { return Some(("CurseForge".into(), project.to_string(), file.to_string())); }
        }
    }
    if let Ok(bytes) = fs::read(dir.join("profile.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let linked = value.get("metadata").and_then(|m| m.get("linked_data")).or_else(|| value.get("linked_data"));
            if let Some(linked) = linked {
                let project = text(linked, "project_id");
                let version = text(linked, "version_id");
                if !project.is_empty() && !version.is_empty() { return Some(("Modrinth".into(), project, version)); }
            }
        }
    }
    None
}

#[tauri::command]
pub(crate) fn link_instance_pack(app: tauri::AppHandle, instance_id: String, source: String, project_id: String, version_id: String, version_label: String) -> Result<InstanceInfo, String> {
    if !["Modrinth", "CurseForge"].contains(&source.as_str()) || project_id.trim().is_empty() || version_id.trim().is_empty() {
        return Err("Ungültige Modpack-Verknüpfung.".into());
    }
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    info.pack_source = source;
    info.project_id = project_id.trim().to_string();
    info.pack_version_id = version_id.trim().to_string();
    info.pack_version_label = version_label.chars().filter(|c| !c.is_control()).take(120).collect();
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    log_info(&app, format!("Instanz mit Modpack verknüpft: {} → {} {}", info.name, info.pack_source, info.project_id));
    Ok(info)
}

/// Meldet den Fortschritt einer Modpack-Installation an die Oberfläche.
/// stage: "link" | "archive" | "extract" | "mods"
pub(crate) fn emit_pack_progress(app: &tauri::AppHandle, stage: &str, message: &str, current: u64, total: u64) {
    let _ = app.emit("pack-install-progress", serde_json::json!({
        "stage": stage, "message": message, "current": current, "total": total
    }));
}

#[tauri::command]
pub(crate) async fn check_pack_update(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<PackUpdate>, String> {
    let base = instance_path(&app, &instance_id)?;
    let data = fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?;
    let info: InstanceInfo = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
    let pack_source = if info.pack_source.is_empty() { info.source.clone() } else { info.pack_source.clone() };
    if !["Modrinth", "CurseForge"].contains(&pack_source.as_str()) || info.project_id.is_empty() {
        return Err("Für diese Instanz sind keine Modpack-Projektdaten gespeichert. Sie muss neu installiert werden, damit Modhaven Updates zuordnen kann.".into());
    }
    if info.pack_version_id.is_empty() { return Err("Die installierte Pack-Version ist nicht gespeichert. Modhaven kann Updates für diese Instanz nicht zuordnen.".into()); }
    let pack = Pack { source:pack_source.clone(), id:info.project_id.clone(), slug:String::new(), title:info.name.clone(), description:String::new(), icon:String::new(), url:String::new(), downloads:0, version:info.version.clone(), loader:info.loader.clone(), score:0 };
    let releases = get_pack_versions(pack, curseforge_key).await?;
    let Some(latest) = releases.first() else { return Ok(None); };
    if latest.id == info.pack_version_id { return Ok(None); }
    Ok(Some(PackUpdate { instance_id, current_label:if !info.pack_version_label.is_empty(){info.pack_version_label.clone()}else{releases.iter().find(|r| r.id == info.pack_version_id).map(|r| r.label.clone()).unwrap_or_else(|| info.pack_version_id.clone())}, latest_label:latest.label.clone(), game_version:latest.game_version.clone(), loader:latest.loader.clone() }))
}

pub(crate) async fn pack_archive_url(client: &reqwest::Client, pack: &Pack, key: &str, selected_id: &str) -> Result<String, String> {
    if pack.source == "Modrinth" {
        let versions: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", pack.id)).send().await
            .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        for version in versions.as_array().into_iter().flatten().filter(|v| selected_id.is_empty() || text(v,"id") == selected_id) {
            if let Some(files) = version.get("files").and_then(Value::as_array) {
                if let Some(file) = files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(".mrpack")) {
                    let url = text(file, "url"); if !url.is_empty() { return Ok(url); }
                }
            }
        }
        return Err("Modrinth hat kein .mrpack-Archiv für dieses Pack gefunden.".into());
    }
    if key.trim().is_empty() { return Err("Zum Installieren von CurseForge-Packs zuerst einen API-Key verbinden.".into()); }
    let response: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50", pack.id)).header("x-api-key", key).send().await
        .map_err(|e| format!("CurseForge: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let files = response.get("data").and_then(Value::as_array).ok_or("CurseForge hat keine Pack-Dateien zurückgegeben.")?;
    for file in files.iter().filter(|f| selected_id.is_empty() || f.get("id").map(Value::to_string).as_deref() == Some(selected_id)) {
        if !text(file, "fileName").to_lowercase().ends_with(".zip") { continue; }
        check_curseforge_file_available(file, "dieses Modpack")?;
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let response = client.get(format!("https://api.curseforge.com/v1/mods/{}/files/{file_id}/download-url", pack.id)).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
            if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "dieses Modpack")); }
            let result: Value = response.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok(url); }
    }
    Err("CurseForge stellt für diese Modpack-Version keinen Download-Link bereit. Wenn der Autor Drittanbieter-Downloads gesperrt hat, kann Modhaven diese Sperre nicht umgehen.".into())
}

pub(crate) fn extract_zip(bytes: &[u8], destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Pack-Archiv ist ungültig: {e}"))?;
    let mut total_size = 0u64;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        total_size = total_size.saturating_add(entry.size());
        if total_size > 32 * 1024 * 1024 * 1024 { return Err("Das Archiv ist zu groß; maximal 32 GB entpackte Daten sind erlaubt.".into()); }
        let relative = entry.enclosed_name().ok_or("Das Pack-Archiv enthält einen unsicheren Dateipfad.")?.to_path_buf();
        let target = destination.join(relative);
        if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Legt Bytes im gemeinsamen Mod-Cache ab und bindet sie als Hardlink (sonst Kopie) ein.
pub(crate) fn link_or_copy(cached: &Path, target: &Path) -> Result<(), String> {
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    // Zieldatei zuerst entfernen: sonst würde eine geteilte Datei überschrieben.
    let _ = fs::remove_file(target);
    if fs::hard_link(cached, target).is_ok() { return Ok(()); }
    fs::copy(cached, target).map(|_| ()).map_err(|e| e.to_string())
}

pub(crate) fn cache_key(key: &str) -> String {
    key.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect()
}

pub(crate) fn cached_mod_path(cache: Option<&Path>, key: &str) -> Option<PathBuf> {
    let dir = cache?;
    if key.is_empty() { return None; }
    let path = dir.join(format!("{}.jar", cache_key(key)));
    if path.metadata().map(|m| m.len() > 0).unwrap_or(false) { Some(path) } else { None }
}

pub(crate) fn store_mod_bytes(cache: Option<&Path>, key: &str, bytes: &[u8], target: &Path) -> Result<(), String> {
    if let (Some(dir), false) = (cache, key.is_empty()) {
        if fs::create_dir_all(dir).is_ok() {
            let cached = dir.join(format!("{}.jar", cache_key(key)));
            let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
            let part = dir.join(format!("{}.{nanos}.part", cache_key(key)));
            if fs::write(&part, bytes).is_ok() {
                if fs::rename(&part, &cached).is_err() { let _ = fs::remove_file(&part); }
                if cached.is_file() { return link_or_copy(&cached, target); }
            }
        }
    }
    if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
    let _ = fs::remove_file(target);
    fs::write(target, bytes).map_err(|e| e.to_string())
}

/// Zielpfad für eine heruntergeladene Mod: echter Dateiname (URL-dekodiert, bereinigt),
/// sonst ProjektID-DateiID.jar. Bei Namensgleichheit wird die Datei-ID angehängt.
pub(crate) fn pick_mod_target(mods_dir: &Path, raw_name: &str, project_id: &str, file_id: &str) -> PathBuf {
    let bytes = raw_name.as_bytes();
    let mut decoded: Vec<u8> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(value) = std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                decoded.push(value);
                i += 3;
                continue;
            }
        }
        decoded.push(bytes[i]);
        i += 1;
    }
    let name: String = String::from_utf8_lossy(&decoded).chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|') || c.is_control() { '_' } else { c })
        .collect::<String>().trim().to_string();
    let numeric = mods_dir.join(format!("{project_id}-{file_id}.jar"));
    let lower_name = name.to_ascii_lowercase();
    if name.is_empty() || name.starts_with('.') || !(lower_name.ends_with(".jar") || lower_name.ends_with(".zip")) { return numeric; }
    let candidate = mods_dir.join(&name);
    if candidate.exists() {
        let stem = &name[..name.len() - 4];
        return mods_dir.join(format!("{stem}-{file_id}.jar"));
    }
    candidate
}

/// Dateiname einer CurseForge-Datei (API-Abfrage).
pub(crate) async fn cf_file_name(client: &reqwest::Client, key: &str, project_id: &str, file_id: &str) -> Option<String> {
    let value: Value = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}")).header("x-api-key", key).send().await.ok()?.json().await.ok()?;
    let name = text(value.get("data")?, "fileName");
    if name.is_empty() { None } else { Some(name) }
}

/// Zielordner fuer eine heruntergeladene Datei: .zip -> resourcepacks bzw. shaderpacks, sonst mods.
pub(crate) async fn cf_target_dir(client: &reqwest::Client, key: &str, project_id: &str, minecraft_dir: &Path, mods_dir: &Path, name: &str) -> PathBuf {
    if !name.to_ascii_lowercase().ends_with(".zip") { return mods_dir.to_path_buf(); }
    let class_id = async {
        let value: Value = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}")).header("x-api-key", key).send().await.ok()?.json().await.ok()?;
        value.get("data")?.get("classId")?.as_u64()
    }.await.unwrap_or(0);
    let dir = minecraft_dir.join(if class_id == 6552 { "shaderpacks" } else { "resourcepacks" });
    let _ = fs::create_dir_all(&dir);
    dir
}

pub(crate) fn content_dir(base: &Path, kind: &str) -> PathBuf {
    base.join(".minecraft").join(match kind { "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => "mods" })
}

pub(crate) fn copy_folder_contents(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.exists() { return Ok(()); }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path(); let to = destination.join(entry.file_name());
        if from.is_dir() { copy_folder_contents(&from, &to)?; }
        else if from.is_file() { let _ = fs::remove_file(&to); fs::copy(from, to).map_err(|e| e.to_string())?; }
    }
    Ok(())
}

#[tauri::command]
pub(crate) async fn install_pack(app: tauri::AppHandle, pack: Pack, instance_name: String, curseforge_key: String, pack_version_id: String, pack_version_label: String) -> Result<InstanceInfo, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (modpack launcher)")).build().map_err(|e| e.to_string())?;
    emit_pack_progress(&app, "link", "", 0, 0);
    let url = pack_archive_url(&client, &pack, &curseforge_key, &pack_version_id).await?;
    let response = client.get(url).send().await.map_err(|e| format!("Pack-Download: {e}"))?;
    if pack.source == "CurseForge" && !response.status().is_success() { return Err(curseforge_download_error(response.status(), "dieses Modpack")); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let archive_total = response.content_length().unwrap_or(0);
    let mut archive: Vec<u8> = Vec::new();
    let mut response = response;
    let mut last_emit: Option<Instant> = None;
    while let Some(chunk) = response.chunk().await.map_err(|e| format!("Pack-Download: {e}"))? {
        archive.extend_from_slice(&chunk);
        if last_emit.map_or(true, |t| t.elapsed().as_millis() >= 150) {
            last_emit = Some(Instant::now());
            emit_pack_progress(&app, "archive", "", archive.len() as u64, archive_total);
        }
    }
    emit_pack_progress(&app, "archive", "", archive.len() as u64, archive_total);
    let mut instance = create_instance(app.clone(), instance_name, pack.version.clone(), pack.loader.clone(), String::new())?;
    let base = PathBuf::from(&instance.path);
    let stage = base.join(".modhaven-import");
    let result = async {
        emit_pack_progress(&app, "extract", "", 0, 0);
        extract_zip(&archive, &stage)?;
        let manifest_memory = if stage.join("manifest.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("manifest.json")).map_err(|e| e.to_string())?).ok().and_then(|manifest| curseforge_manifest_memory_mb(&manifest))
        } else if stage.join("modrinth.index.json").is_file() {
            serde_json::from_slice::<Value>(&fs::read(stage.join("modrinth.index.json")).map_err(|e| e.to_string())?).ok().and_then(|index| index.get("modhaven").and_then(|v| v.get("recommendedMemoryMb")).and_then(Value::as_u64).map(|v| v as u32).or_else(|| parse_author_memory_mb(&text(&index, "summary"))))
        } else { None };
        instance.author_memory_mb = manifest_memory.or(get_author_memory_recommendation(&client, &pack, &curseforge_key).await);
        if let Some(value) = instance.author_memory_mb { apply_author_memory(&mut instance, value); }
        let (version, loader) = if stage.join("modrinth.index.json").exists() {
            import_modrinth_pack(&app, &client, &stage, &base).await?
        } else {
            import_curseforge_pack(&app, &client, &stage, &base, &curseforge_key).await?
        };
        if !version.is_empty() { instance.version = version; }
        if !loader.is_empty() {
            let lower = loader.to_lowercase();
            let name = if lower.contains("neoforge") { "NeoForge" } else if lower.contains("fabric") { "Fabric" } else if lower.contains("quilt") { "Quilt" } else if lower.contains("forge") { "Forge" } else { "Modloader" };
            instance.loader_version = loader.split_whitespace().last().unwrap_or("").trim_start_matches("forge-").trim_start_matches("neoforge-").trim_start_matches("fabric-").trim_start_matches("quilt-").to_string();
            instance.loader = name.into();
        }
        instance.source = pack.source.clone();
        instance.project_id = pack.id.clone();
        instance.pack_version_id = pack_version_id.clone();
        instance.pack_version_label = pack_version_label.clone();
        if !pack.icon.starts_with("https://") { /* kein Icon vorhanden */ } else if let Ok(response) = client.get(&pack.icon).send().await {
            if response.status().is_success() {
                let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
                let lower = pack.icon.to_ascii_lowercase();
                let ext = if content_type.contains("jpeg") || content_type.contains("jpg") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if content_type.contains("webp") || lower.ends_with(".webp") { "webp" } else { "png" };
                if let Ok(bytes) = response.bytes().await {
                    if !bytes.is_empty() && bytes.len() <= 2 * 1024 * 1024 { store_instance_icon(&base, &mut instance, &bytes, ext); }
                }
            }
        }
        let metadata = serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?;
        fs::write(base.join("modhaven-instance.json"), metadata).map_err(|e| e.to_string())?;
        fs::write(base.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\nQuelle: {}\n", instance.version, instance.loader, instance.source)).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    }.await;
    let _ = fs::remove_dir_all(&stage);
    if let Err(error) = result { let _ = fs::remove_dir_all(&base); return Err(error); }
    Ok(instance)
}
