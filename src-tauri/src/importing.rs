//! Import von Instanzen und Modpacks.

use crate::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ImportCandidate {
    pub(crate) path: String,
    pub(crate) name: String,
    pub(crate) launcher: String,
    pub(crate) version: String,
    pub(crate) loader: String,
    pub(crate) loader_version: String,
    pub(crate) mod_count: u32,
    pub(crate) guessed: bool,
}

/// Rät den Modloader anhand der Mod-Dateien (Fabric/Quilt/Forge/NeoForge).
pub(crate) fn guess_loader_from_mods(mods: &Path) -> String {
    let Ok(entries) = fs::read_dir(mods) else { return String::new() };
    let (mut fabric, mut quilt, mut forge, mut neoforge) = (0u32, 0u32, 0u32, 0u32);
    for entry in entries.flatten().take(80) {
        let path = entry.path();
        if !path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("jar")) { continue; }
        let Ok(file) = fs::File::open(&path) else { continue };
        let Ok(mut archive) = zip::ZipArchive::new(file) else { continue };
        if archive.by_name("fabric.mod.json").is_ok() { fabric += 1; }
        if archive.by_name("quilt.mod.json").is_ok() { quilt += 1; }
        if archive.by_name("META-INF/neoforge.mods.toml").is_ok() { neoforge += 1; }
        if archive.by_name("META-INF/mods.toml").is_ok() { forge += 1; }
    }
    let best = [("fabric", fabric), ("forge", forge), ("neoforge", neoforge), ("quilt", quilt)]
        .into_iter().max_by_key(|(_, count)| *count);
    match best { Some((name, count)) if count > 0 => name.to_string(), _ => String::new() }
}

pub(crate) fn read_curseforge_instance(dir: &Path) -> Option<ImportCandidate> {
    let value: Value = serde_json::from_slice(&fs::read(dir.join("minecraftinstance.json")).ok()?).ok()?;
    let folder_name = dir.file_name()?.to_string_lossy().to_string();
    let base = value.get("baseModLoader").unwrap_or(&Value::Null);
    let mut version = text(&value, "gameVersion");
    if version.is_empty() { version = text(base, "minecraftVersion"); }
    let (loader_name, mut loader_version) = parse_imported_loader(&text(base, "name"));
    // CurseForge hängt bei Fabric/Quilt die Minecraft-Version an ("0.15.11-1.20.1").
    let suffix = format!("-{version}");
    if !version.is_empty() && loader_version.ends_with(&suffix) {
        loader_version.truncate(loader_version.len() - suffix.len());
    }
    let name = text(&value, "name");
    Some(ImportCandidate {
        path: dir.to_string_lossy().to_string(),
        name: if name.trim().is_empty() { folder_name } else { name },
        launcher: "CurseForge".into(),
        version,
        loader: loader_name.to_ascii_lowercase(),
        loader_version,
        mod_count: count_jars(&dir.join("mods")),
        guessed: false,
    })
}

pub(crate) fn read_generic_instance(dir: &Path, launcher: &str) -> Option<ImportCandidate> {
    let looks_like_instance = ["mods", "saves", "config", "options.txt", "resourcepacks"].iter().any(|name| dir.join(name).exists());
    if !looks_like_instance { return None; }
    let loader = guess_loader_from_mods(&dir.join("mods"));
    Some(ImportCandidate {
        path: dir.to_string_lossy().to_string(),
        name: dir.file_name()?.to_string_lossy().to_string(),
        launcher: if launcher.is_empty() { "Ordner".into() } else { launcher.to_string() },
        version: String::new(),
        guessed: !loader.is_empty(),
        loader,
        loader_version: String::new(),
        mod_count: count_jars(&dir.join("mods")),
    })
}

pub(crate) fn classify_instance_dir(dir: &Path, launcher: &str) -> Option<ImportCandidate> {
    if dir.join("minecraftinstance.json").is_file() { read_curseforge_instance(dir) } else { read_generic_instance(dir, launcher) }
}

/// Sucht Instanzen der CurseForge-App und der Modrinth-App (Standardorte) sowie im angegebenen Ordner.
#[tauri::command]
pub(crate) fn find_importable_instances(app: tauri::AppHandle, search_path: String) -> Result<Vec<ImportCandidate>, String> {
    scan_importable(&app, &search_path)
}

pub(crate) fn scan_importable(app: &tauri::AppHandle, search_path: &str) -> Result<Vec<ImportCandidate>, String> {
    let own_root = instances_root(&app).ok().and_then(|p| p.canonicalize().ok());
    let mut roots: Vec<(PathBuf, &str)> = Vec::new();
    if let Ok(home) = app.path().home_dir() {
        roots.push((home.join("curseforge").join("minecraft").join("Instances"), "CurseForge"));
    }
    if let Ok(documents) = app.path().document_dir() {
        roots.push((documents.join("curseforge").join("minecraft").join("Instances"), "CurseForge"));
    }
    if let Ok(data) = app.path().data_dir() {
        roots.push((data.join("ModrinthApp").join("profiles"), "Modrinth App"));
        roots.push((data.join("com.modrinth.theseus").join("profiles"), "Modrinth App"));
    }
    let mut singles: Vec<PathBuf> = Vec::new();
    let search = search_path.trim();
    if !search.is_empty() {
        let chosen = PathBuf::from(search);
        for (sub, launcher) in [("profiles", "Modrinth App"), ("ModrinthApp/profiles", "Modrinth App"), ("Instances", "CurseForge"), ("minecraft/Instances", "CurseForge"), ("curseforge/minecraft/Instances", "CurseForge")] {
            let candidate = chosen.join(sub);
            if candidate.is_dir() { roots.push((candidate, launcher)); }
        }
        roots.push((chosen.clone(), ""));
        singles.push(chosen);
    }

    let mut seen: HashSet<PathBuf> = HashSet::new();
    let mut found: Vec<ImportCandidate> = Vec::new();
    let mut consider = |dir: &Path, launcher: &str, found: &mut Vec<ImportCandidate>| {
        let Ok(canonical) = dir.canonicalize() else { return };
        if own_root.as_ref().is_some_and(|own| canonical.starts_with(own)) { return; }
        if dir.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.')) { return; }
        if !seen.insert(canonical) { return; }
        if let Some(candidate) = classify_instance_dir(dir, launcher) { found.push(candidate); }
    };
    for single in &singles { consider(single, "", &mut found); }
    for (root, launcher) in &roots {
        let Ok(entries) = fs::read_dir(root) else { continue };
        for entry in entries.flatten() {
            if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
                consider(&entry.path(), launcher, &mut found);
            }
            if found.len() >= 200 { break; }
        }
    }
    found.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(found)
}

/// Kopiert einen fremden Instanzordner nach `dst` und meldet den Fortschritt.
pub(crate) fn copy_instance_folder(app: &tauri::AppHandle, src: &Path, dst: &Path) -> Result<(), String> {
    const SKIP_TOP: [&str; 9] = ["minecraftinstance.json", "profile.json", ".curseclient", "logs", "crash-reports", "libraries", "assets", "versions", "natives"];
    fn collect(dir: &Path, relative: &Path, top: bool, files: &mut Vec<(PathBuf, u64)>) {
        let Ok(entries) = fs::read_dir(dir) else { return };
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if top && SKIP_TOP.iter().any(|skip| name.eq_ignore_ascii_case(skip)) { continue; }
            let rel = relative.join(&name);
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => collect(&entry.path(), &rel, false, files),
                Ok(kind) if kind.is_file() => files.push((rel, entry.metadata().map(|m| m.len()).unwrap_or(0))),
                _ => {}
            }
        }
    }
    let mut files = Vec::new();
    collect(src, Path::new(""), true, &mut files);
    let total: u64 = files.iter().map(|(_, size)| *size).sum();
    let mut copied = 0u64;
    let mut last_emit: Option<Instant> = None;
    let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": 0u64, "total": total }));
    for (relative, size) in &files {
        let from = src.join(relative);
        let to = dst.join(relative);
        if let Some(parent) = to.parent() { fs::create_dir_all(parent).map_err(|e| format!("Ordner konnte nicht erstellt werden: {e}"))?; }
        fs::copy(&from, &to).map_err(|e| format!("Datei konnte nicht kopiert werden ({}): {e}", relative.display()))?;
        copied += *size;
        if last_emit.map_or(true, |t| t.elapsed().as_millis() >= 150) {
            last_emit = Some(Instant::now());
            let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": copied, "total": total }));
        }
    }
    let _ = app.emit("instance-import-progress", serde_json::json!({ "copied": total, "total": total }));
    Ok(())
}

/// Importiert eine Instanz aus einem fremden Launcher-Ordner durch Kopieren (Original bleibt unverändert).
#[tauri::command]
pub(crate) async fn import_instance_folder(app: tauri::AppHandle, source_path: String, launcher: String, name: String, version: String, loader: String, loader_version: String) -> Result<InstanceInfo, String> {
    let source = PathBuf::from(source_path.trim());
    if !source.is_dir() { return Err("Der Quellordner wurde nicht gefunden.".into()); }
    if version.trim().is_empty() { return Err("Bitte wähle die Minecraft-Version der Instanz.".into()); }
    let source_canonical = source.canonicalize().map_err(|e| e.to_string())?;
    let root_canonical = instances_root(&app)?.canonicalize().map_err(|e| e.to_string())?;
    if source_canonical.starts_with(&root_canonical) { return Err("Dieser Ordner gehört bereits zu Modhaven.".into()); }
    if root_canonical.starts_with(&source_canonical) { return Err("Der Modhaven-Speicherort liegt in diesem Ordner. Wähle den Ordner der einzelnen Instanz.".into()); }

    let mut instance = create_instance(app.clone(), name, version, loader, loader_version)?;
    let base = PathBuf::from(&instance.path);
    log_info(&app, format!("Import aus {launcher}: {} → {}", source.display(), base.display()));
    let app_for_copy = app.clone();
    let destination = base.join(".minecraft");
    let source_for_copy = source.clone();
    let copy_result = tauri::async_runtime::spawn_blocking(move || copy_instance_folder(&app_for_copy, &source_for_copy, &destination))
        .await.map_err(|e| e.to_string())?;
    if let Err(error) = copy_result {
        let _ = fs::remove_dir_all(&base);
        log_error(&app, format!("Import fehlgeschlagen: {error}"));
        return Err(error);
    }
    let launcher_label: String = launcher.chars().filter(|c| !c.is_control()).take(40).collect();
    instance.source = format!("Importiert ({})", launcher_label.trim());
    if let Some((pack_source, project_id, version_id)) = read_pack_link(&source) {
        instance.pack_source = pack_source;
        instance.project_id = project_id;
        instance.pack_version_id = version_id;
    }
    let icon = match find_local_icon(&source) { Some(found) => Some(found), None => fetch_thumbnail_icon(&source).await };
    if let Some((bytes, ext)) = icon { store_instance_icon(&base, &mut instance, &bytes, &ext); }
    fs::write(base.join("modhaven-instance.json"), serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    // Mods einlesen (schreibt die Mod-Liste in die Instanzdatei)
    let _ = list_instance_mods_blocking(app.clone(), instance.id.clone());
    let imported: InstanceInfo = serde_json::from_slice(&fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    log_info(&app, format!("Import abgeschlossen: {}", imported.name));
    Ok(imported)
}

/// Sucht ein Icon im Quellordner (CurseForge: profileImage.png bzw. profileImagePath, sonst icon.png usw.).
pub(crate) fn find_local_icon(dir: &Path) -> Option<(Vec<u8>, String)> {
    let mut paths: Vec<PathBuf> = Vec::new();
    if let Ok(bytes) = fs::read(dir.join("minecraftinstance.json")) {
        if let Ok(value) = serde_json::from_slice::<Value>(&bytes) {
            let configured = text(&value, "profileImagePath");
            if !configured.is_empty() {
                let path = PathBuf::from(&configured);
                paths.push(if path.is_absolute() { path } else { dir.join(path) });
            }
        }
    }
    for name in ["profileImage.png", "profileImage.jpg", "profileImage.jpeg", "icon.png", "icon.jpg", "icon.jpeg", "icon.webp", "logo.png", "instance-icon.png"] {
        paths.push(dir.join(name));
    }
    for path in paths {
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp") { continue; }
        if let Ok(bytes) = fs::read(&path) {
            if !bytes.is_empty() && bytes.len() <= 2 * 1024 * 1024 { return Some((bytes, ext)); }
        }
    }
    None
}

/// Lädt als Ersatz das Pack-Logo, das die CurseForge-App in minecraftinstance.json speichert.
pub(crate) async fn fetch_thumbnail_icon(dir: &Path) -> Option<(Vec<u8>, String)> {
    let value: Value = serde_json::from_slice(&fs::read(dir.join("minecraftinstance.json")).ok()?).ok()?;
    let url = text(value.get("installedModpack").unwrap_or(&Value::Null), "thumbnailUrl");
    if !url.starts_with("https://") { return None; }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3").timeout(std::time::Duration::from_secs(15)).build().ok()?;
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() { return None; }
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let ext = if content_type.contains("png") { "png" } else if content_type.contains("jpeg") || content_type.contains("jpg") { "jpg" } else if content_type.contains("webp") { "webp" }
        else {
            let lower = url.to_ascii_lowercase();
            if lower.ends_with(".png") { "png" } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if lower.ends_with(".webp") { "webp" } else { return None; }
        };
    let bytes = response.bytes().await.ok()?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 { return None; }
    Some((bytes.to_vec(), ext.to_string()))
}

pub(crate) fn store_instance_icon(base: &Path, info: &mut InstanceInfo, bytes: &[u8], ext: &str) {
    let mime = match ext { "png" => "image/png", "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", _ => return };
    info.icon = format!("data:{mime};base64,{}", encode_base64(bytes));
    let _ = base;
}

/// Lädt fehlende Icons für bereits importierte Instanzen nach (Zuordnung über den Namen).
#[tauri::command]
pub(crate) async fn restore_import_icons(app: tauri::AppHandle, search_path: String) -> Result<Vec<InstanceInfo>, String> {
    let candidates = scan_importable(&app, &search_path)?;
    let root = instances_root(&app)?;
    let mut updated = Vec::new();
    for entry in fs::read_dir(&root).map_err(|e| e.to_string())?.flatten() {
        let base = entry.path();
        let manifest = base.join("modhaven-instance.json");
        let Ok(bytes) = fs::read(&manifest) else { continue };
        let Ok(mut info) = serde_json::from_slice::<InstanceInfo>(&bytes) else { continue };
        if !info.icon.is_empty() || !info.source.starts_with("Importiert") { continue; }
        let Some(candidate) = candidates.iter().find(|c| c.name.eq_ignore_ascii_case(&info.name)) else { continue };
        let source = PathBuf::from(&candidate.path);
        let icon = match find_local_icon(&source) { Some(found) => Some(found), None => fetch_thumbnail_icon(&source).await };
        let Some((icon_bytes, ext)) = icon else { continue };
        store_instance_icon(&base, &mut info, &icon_bytes, &ext);
        if let Ok(data) = serde_json::to_vec_pretty(&info) {
            if fs::write(&manifest, data).is_ok() { updated.push(info); }
        }
    }
    Ok(updated)
}

pub(crate) fn import_modhaven_instance_archive(app: tauri::AppHandle, archive_path: String) -> Result<InstanceInfo, String> {
    let archive_file = fs::File::open(&archive_path).map_err(|e| format!("Datei konnte nicht geöffnet werden: {e}"))?;
    let mut archive = zip::ZipArchive::new(archive_file).map_err(|e| format!("Die Datei ist kein gültiges Modhaven-Archiv: {e}"))?;
    let root = instances_root(&app)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let stage = root.join(format!(".import-{stamp}"));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let result = (|| -> Result<InstanceInfo, String> {
        let mut total_size = 0u64;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            total_size = total_size.saturating_add(entry.size());
            if total_size > 32 * 1024 * 1024 * 1024 { return Err("Das Archiv ist zu groß; maximal 32 GB entpackte Instanzdaten sind erlaubt.".into()); }
            let relative = entry.enclosed_name().ok_or("Das Archiv enthält einen unsicheren Dateipfad.")?.to_path_buf();
            let target = stage.join(relative);
            if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
            if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
        }
        if !stage.join(".minecraft").is_dir() { return Err("Das Archiv enthält keine Modhaven-Instanzdaten.".into()); }
        let manifest = stage.join("modhaven-instance.json");
        let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|_| "Im Archiv fehlt die Modhaven-Instanzbeschreibung.")?).map_err(|e| format!("Die Instanzbeschreibung ist ungültig: {e}"))?;
        let original_name = if info.name.trim().is_empty() { "Importierte Instanz".to_string() } else { info.name.trim().to_string() };
        validate_folder_name(&original_name)?;
        let mut name = original_name.clone();
        let mut suffix = 2;
        while root.join(&name).exists() { name = format!("{original_name} ({suffix})"); suffix += 1; }
        validate_folder_name(&name)?;
        let id = format!("{}-{stamp}", safe_component(&name));
        let destination = root.join(&name);
        info.id = id;
        info.name = name;
        info.path = destination.to_string_lossy().to_string();
        info.java_path.clear();
        fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
        fs::rename(&stage, &destination).map_err(|e| format!("Importierte Instanz konnte nicht abgelegt werden: {e}"))?;
        Ok(info)
    })();
    if result.is_err() { let _ = fs::remove_dir_all(&stage); }
    result
}

pub(crate) async fn import_modrinth_pack(app: &tauri::AppHandle, client: &reqwest::Client, stage: &Path, instance_path: &Path) -> Result<(String, String), String> {
    let index_path = stage.join("modrinth.index.json");
    let index: Value = serde_json::from_slice(&fs::read(&index_path).map_err(|_| "Das Modrinth-Archiv enthält keine Indexdatei.")?).map_err(|e| e.to_string())?;
    let dependencies = index.get("dependencies").unwrap_or(&Value::Null);
    let minecraft = text(dependencies, "minecraft");
    let loader = ["fabric-loader", "forge", "neoforge", "quilt-loader"].iter().find_map(|name| {
        let value = text(dependencies, name); if value.is_empty() { None } else { Some(format!("{name} {value}")) }
    }).unwrap_or_default();
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let total_files = index.get("files").and_then(Value::as_array).into_iter().flatten()
        .filter(|f| text(f.get("env").unwrap_or(&Value::Null), "client") != "unsupported" && f.get("downloads").and_then(Value::as_array).is_some_and(|d| !d.is_empty()))
        .count() as u64;
    let mut done_files = 0u64;
    emit_pack_progress(app, "mods", "", 0, total_files);
    let cache_dir: Option<PathBuf> = shared_minecraft_dir(app).ok().map(|d| d.join("mod-cache"));
    let mut jobs: Vec<(String, PathBuf, String, String)> = Vec::new();
    for file in index.get("files").and_then(Value::as_array).into_iter().flatten() {
        if text(file.get("env").unwrap_or(&Value::Null), "client") == "unsupported" { continue; }
        let relative = text(file, "path");
        let relative_path = Path::new(&relative);
        if relative.is_empty() || relative_path.is_absolute() || relative_path.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)) {
            return Err("Das Modrinth-Archiv enthält einen unsicheren Dateipfad.".into());
        }
        let Some(url) = file.get("downloads").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str) else { continue; };
        let parsed_url = reqwest::Url::parse(url).map_err(|_| "Das Modrinth-Archiv enthält eine ungültige Download-Adresse.")?;
        let host = parsed_url.host_str().unwrap_or_default();
        if parsed_url.scheme() != "https" || !(host == "cdn.modrinth.com" || host == "github.com" || host.ends_with(".github.com") || host == "raw.githubusercontent.com" || host == "gitlab.com" || host.ends_with(".gitlab.com")) {
            return Err(format!("Der Download-Host {host} ist in einem Modrinth-Archiv nicht zugelassen."));
        }
        let target = minecraft_dir.join(relative_path);
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let label = relative_path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let key = text(file.get("hashes").unwrap_or(&Value::Null), "sha1");
        jobs.push((url.to_string(), target, label, if key.is_empty() { key } else { format!("mr-{key}") }));
    }
    let mut downloads = stream::iter(jobs.into_iter().map(|(url, target, label, key)| {
        let client = client.clone();
        let cache = cache_dir.clone();
        async move {
            let mut last = String::new();
            for _ in 0..3 {
                let attempt: Result<(), String> = async {
                    if let Some(cached) = cached_mod_path(cache.as_deref(), &key) {
                        if link_or_copy(&cached, &target).is_ok() { return Ok(()); }
                    }
                    let response = client.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                    store_mod_bytes(cache.as_deref(), &key, &bytes, &target)
                }.await;
                match attempt { Ok(()) => return (label, Ok(())), Err(e) => last = e }
            }
            (label, Err(last))
        }
    })).buffer_unordered(8);
    while let Some((label, result)) = downloads.next().await {
        result?;
        done_files += 1;
        emit_pack_progress(app, "mods", &label, done_files, total_files);
    }
    copy_folder_contents(&stage.join("overrides"), &minecraft_dir)?;
    copy_folder_contents(&stage.join("client-overrides"), &minecraft_dir)?;
    Ok((minecraft, loader))
}

pub(crate) async fn import_curseforge_pack(app: &tauri::AppHandle, client: &reqwest::Client, stage: &Path, instance_path: &Path, key: &str) -> Result<(String, String), String> {
    let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|_| "Das CurseForge-Archiv enthält keine manifest.json.")?).map_err(|e| e.to_string())?;
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let overrides = text(&manifest, "overrides"); if !overrides.is_empty() { copy_folder_contents(&stage.join(safe_archive_subpath(&overrides)?), &minecraft_dir)?; }
    let mods_dir = minecraft_dir.join("mods"); fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    let total_files = manifest.get("files").and_then(Value::as_array).into_iter().flatten()
        .filter(|f| f.get("required").and_then(Value::as_bool) != Some(false)).count() as u64;
    let mut done_files = 0u64;
    emit_pack_progress(app, "mods", "", 0, total_files);
    let cache_dir: Option<PathBuf> = shared_minecraft_dir(app).ok().map(|d| d.join("mod-cache"));
    let blocked: std::sync::Arc<Mutex<Vec<String>>> = Default::default();
    let mut jobs: Vec<(String, String)> = Vec::new();
    for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
        if file.get("required").and_then(Value::as_bool) == Some(false) { continue; }
        let project_id = file.get("projectID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        let file_id = file.get("fileID").and_then(Value::as_u64).map(|id| id.to_string()).unwrap_or_default();
        if project_id.is_empty() || file_id.is_empty() { continue; }
        if key.trim().is_empty() { return Err("Dieses CurseForge-Archiv verweist auf Downloads. Verbinde zuerst deinen CurseForge-API-Key; Dateien im Ordner overrides funktionieren auch ohne Key.".into()); }
        jobs.push((project_id, file_id));
    }
    let mut downloads = stream::iter(jobs.into_iter().map(|(project_id, file_id)| {
        let client = client.clone();
        let mods_dir = mods_dir.clone();
        let minecraft_dir = minecraft_dir.clone();
        let cache = cache_dir.clone();
        let blocked = blocked.clone();
        async move {
            let mut last = String::new();
            let mut label = format!("{project_id}-{file_id}.jar");
            let cf_key = format!("cf-{project_id}-{file_id}");
            if let Some(cached) = cached_mod_path(cache.as_deref(), &cf_key) {
                let mut saved = cache.as_deref().and_then(|d| fs::read_to_string(d.join(format!("{}.name", cache_key(&cf_key)))).ok()).unwrap_or_default();
                if saved.trim().is_empty() {
                    if let Some(real) = cf_file_name(&client, key, &project_id, &file_id).await {
                        if let Some(dir) = cache.as_deref() { let _ = fs::write(dir.join(format!("{}.name", cache_key(&cf_key))), &real); }
                        saved = real;
                    }
                }
                let target_dir = cf_target_dir(&client, key, &project_id, &minecraft_dir, &mods_dir, &saved).await;
                let target = pick_mod_target(&target_dir, &saved, &project_id, &file_id);
                if link_or_copy(&cached, &target).is_ok() { return (label, Ok(())); }
            }
            for _ in 0..3 {
                let attempt: Result<Option<String>, String> = async {
                    let result_response = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}/download-url")).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
                    if result_response.status().as_u16() == 403 { return Ok(None); }
                    if !result_response.status().is_success() { return Err(curseforge_download_error(result_response.status(), "eine Modpack-Datei")); }
                    let result: Value = result_response.json().await.map_err(|e| e.to_string())?;
                    let Some(url) = result.get("data").and_then(Value::as_str) else { return Ok(None); };
                    let name = url.rsplit('/').next().unwrap_or_default().to_string();
                    let response = client.get(url).send().await.map_err(|e| e.to_string())?;
                    if response.status().as_u16() == 403 { return Ok(None); }
                    if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "eine Modpack-Datei")); }
                    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
                    let target_dir = cf_target_dir(&client, key, &project_id, &minecraft_dir, &mods_dir, &name).await;
                    let target = pick_mod_target(&target_dir, &name, &project_id, &file_id);
                    store_mod_bytes(cache.as_deref(), &cf_key, &bytes, &target)?;
                    if let Some(dir) = cache.as_deref() { let _ = fs::write(dir.join(format!("{}.name", cache_key(&cf_key))), &name); }
                    Ok(Some(name))
                }.await;
                match attempt {
                    Ok(name) => {
                        match name {
                            Some(n) => label = n,
                            None => { if let Ok(mut list) = blocked.lock() { list.push(format!("{project_id}:{file_id}")); } }
                        }
                        return (label, Ok(()));
                    }
                    Err(e) => last = e,
                }
            }
            (label, Err(last))
        }
    })).buffer_unordered(8);
    while let Some((label, result)) = downloads.next().await {
        result?;
        done_files += 1;
        emit_pack_progress(app, "mods", &label, done_files, total_files);
    }
    let blocked_list = blocked.lock().map(|list| list.clone()).unwrap_or_default();
    if !blocked_list.is_empty() {
        let mut content = String::from("Diese Mods erlauben keinen Download über Drittanbieter-Launcher.\r\nLade sie auf curseforge.com herunter (Dateien-Reiter, Datei-ID beachten) und lege sie in den Ordner mods.\r\n\r\n");
        let mut details: Vec<Value> = Vec::new();
        for entry in &blocked_list {
            let (pid, fid) = entry.split_once(':').unwrap_or((entry.as_str(), ""));
            let mut name = String::new();
            let mut file_name = String::new();
            let mut fingerprint = 0u64;
            let mut kind = "mod";
            let mut url = format!("https://www.curseforge.com/projects/{pid}");
            match client.get(format!("https://api.curseforge.com/v1/mods/{pid}/files/{fid}")).header("x-api-key", key).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    match resp.json::<Value>().await {
                        Ok(v) if v.get("data").is_some() => { let data = v.get("data").unwrap_or(&Value::Null); file_name = text(data, "fileName"); fingerprint = data.get("fileFingerprint").and_then(Value::as_u64).unwrap_or(0); }
                        Ok(_) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Dateiinfo ohne Daten (HTTP {status}).")),
                        Err(error) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Dateiinfo nicht lesbar (HTTP {status}, {error}).")),
                    }
                }
                Err(error) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Dateiinfo nicht abrufbar ({error}).")),
            }
            match client.get(format!("https://api.curseforge.com/v1/mods/{pid}")).header("x-api-key", key).send().await {
                Ok(resp) => {
                    let status = resp.status();
                    match resp.json::<Value>().await {
                        Ok(v) if v.get("data").is_some() => {
                            let data = v.get("data").unwrap_or(&Value::Null);
                            name = text(data, "name");
                            kind = match data.get("classId").and_then(Value::as_u64) { Some(12) => "resourcepack", Some(6552) => "shader", _ => "mod" };
                            let site = text(data.get("links").unwrap_or(&Value::Null), "websiteUrl");
                            if !site.is_empty() { url = format!("{}/download/{fid}", site.trim_end_matches('/')); }
                            else { log_info(app, format!("Gesperrte Mod {pid}:{fid}: keine Webadresse (websiteUrl) von CurseForge erhalten.")); }
                        }
                        Ok(_) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Projektinfo ohne Daten (HTTP {status}).")),
                        Err(error) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Projektinfo nicht lesbar (HTTP {status}, {error}).")),
                    }
                }
                Err(error) => log_info(app, format!("Gesperrte Mod {pid}:{fid}: Projektinfo nicht abrufbar ({error}).")),
            }
            content.push_str(&format!("{} - {}\r\n", if name.is_empty() { pid.to_string() } else { name.clone() }, url));
            details.push(serde_json::json!({ "projectId": pid, "fileId": fid, "name": name, "fileName": file_name, "url": url, "fingerprint": fingerprint, "kind": kind }));
        }
        let _ = fs::write(instance_path.join("modhaven-blocked-mods.json"), serde_json::to_vec_pretty(&details).unwrap_or_default());
        let _ = fs::write(minecraft_dir.join("fehlende-mods.txt"), content);
        let _ = app.emit("pack-install-warning", serde_json::json!({
            "message": format!("{} Mod(s) sind vom Autor für Launcher gesperrt und fehlen. Siehe fehlende-mods.txt im Instanzordner.", blocked_list.len())
        }));
    }
    let minecraft = text(manifest.get("minecraft").unwrap_or(&Value::Null), "version");
    let loader = manifest.get("minecraft").and_then(|m| m.get("modLoaders")).and_then(Value::as_array).and_then(|a| a.first()).map(|v| text(v, "id")).unwrap_or_default();
    Ok((minecraft, loader))
}

pub(crate) fn safe_archive_subpath(value: &str) -> Result<PathBuf, String> {
    let path = Path::new(value);
    if value.is_empty() || path.is_absolute() || path.components().any(|component| matches!(component, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)) {
        return Err("Das Archiv enthält einen unsicheren Ordnerpfad.".into());
    }
    Ok(path.to_path_buf())
}

pub(crate) fn parse_imported_loader(raw: &str) -> (String, String) {
    let value = raw.trim();
    let lower = value.to_lowercase();
    let (name, prefix) = if lower.starts_with("neoforge") { ("NeoForge", "neoforge") }
        else if lower.starts_with("fabric") { ("Fabric", "fabric") }
        else if lower.starts_with("quilt") { ("Quilt", "quilt") }
        else if lower.starts_with("forge") { ("Forge", "forge") }
        else { ("Vanilla", "") };
    let version = value.split_whitespace().last().unwrap_or(value).trim_start_matches(&format!("{prefix}-")).trim_start_matches(&format!("{prefix}_" )).to_string();
    (name.into(), if prefix.is_empty() { String::new() } else { version })
}

#[tauri::command]
pub(crate) async fn import_instance_archive(app: tauri::AppHandle, archive_path: String, curseforge_key: String) -> Result<InstanceInfo, String> {
    let bytes = fs::read(&archive_path).map_err(|e| format!("Datei konnte nicht geöffnet werden: {e}"))?;
    let mut archive = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|e| format!("Die Datei ist kein gültiges Modpack-Archiv: {e}"))?;
    let has_modhaven_manifest = (0..archive.len()).any(|i| archive.by_index(i).ok().is_some_and(|entry| entry.name() == "modhaven-instance.json"));
    drop(archive);
    if has_modhaven_manifest { return import_modhaven_instance_archive(app, archive_path); }

    let root = instances_root(&app)?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let stage = root.join(format!(".import-pack-{stamp}"));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let imported = async {
        emit_pack_progress(&app, "extract", "", 0, 0);
        extract_zip(&bytes, &stage)?;
        let is_modrinth = stage.join("modrinth.index.json").is_file();
        let is_curseforge = stage.join("manifest.json").is_file();
        if !is_modrinth && !is_curseforge { return Err("Das Archiv enthält weder modrinth.index.json noch manifest.json.".to_string()); }
        let (source_name, requested_name, requested_version, author_memory_mb) = if is_modrinth {
            let index: Value = serde_json::from_slice(&fs::read(stage.join("modrinth.index.json")).map_err(|e| e.to_string())?).map_err(|e| format!("Modrinth-Index ist ungültig: {e}"))?;
            let memory = index.get("modhaven").and_then(|v| v.get("recommendedMemoryMb")).and_then(Value::as_u64).map(|v| v as u32).or_else(|| parse_author_memory_mb(&text(&index, "summary")));
            ("Modrinth", text(&index, "name"), text(index.get("dependencies").unwrap_or(&Value::Null), "minecraft"), memory)
        } else {
            let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|e| e.to_string())?).map_err(|e| format!("CurseForge-Manifest ist ungültig: {e}"))?;
            if text(&manifest, "manifestType") != "minecraftModpack" { return Err("Die manifest.json gehört nicht zu einem Minecraft-Modpack.".into()); }
            ("CurseForge", text(&manifest, "name"), text(manifest.get("minecraft").unwrap_or(&Value::Null), "version"), curseforge_manifest_memory_mb(&manifest))
        };
        if requested_version.is_empty() { return Err("Im Modpack fehlt die Minecraft-Version.".into()); }
        let path_stem = Path::new(&archive_path).file_stem().and_then(|s| s.to_str()).unwrap_or("Importiertes Modpack");
        let original_name = if requested_name.trim().is_empty() { path_stem } else { requested_name.trim() };
        validate_folder_name(original_name)?;
        let mut name = original_name.to_string(); let mut suffix = 2;
        while root.join(&name).exists() { name = format!("{original_name} ({suffix})"); suffix += 1; }
        validate_folder_name(&name)?;
        let mut instance = create_instance(app.clone(), name, requested_version, "Vanilla".into(), String::new())?;
        instance.author_memory_mb = author_memory_mb;
        if let Some(value) = author_memory_mb { apply_author_memory(&mut instance, value); }
        let base = PathBuf::from(&instance.path);
        let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (modpack import)").build().map_err(|e| e.to_string())?;
        let result = if is_modrinth { import_modrinth_pack(&app, &client, &stage, &base).await }
            else { import_curseforge_pack(&app, &client, &stage, &base, &curseforge_key).await };
        match result {
            Ok((version, raw_loader)) => {
                if !version.is_empty() { instance.version = version; }
                let (loader, loader_version) = parse_imported_loader(&raw_loader);
                instance.loader = loader; instance.loader_version = loader_version; instance.source = format!("Importiert ({source_name})");
                fs::write(base.join("modhaven-instance.json"), serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                fs::write(base.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {} {}\nQuelle: Importiert ({})\n", instance.version, instance.loader, instance.loader_version, source_name)).map_err(|e| e.to_string())?;
                Ok(instance)
            }
            Err(error) => { let _ = fs::remove_dir_all(&base); Err(error) }
        }
    }.await;
    let _ = fs::remove_dir_all(&stage);
    imported
}
