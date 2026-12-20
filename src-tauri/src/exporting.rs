//! Export von Instanzen.

use crate::*;

pub(crate) fn export_instance_tree(root: &Path, current: &Path, archive: &mut zip::ZipWriter<fs::File>, options: zip::write::SimpleFileOptions, prefix: &str) -> Result<(), String> {
    for entry in fs::read_dir(current).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_symlink() { continue; }
        let relative = path.strip_prefix(root).map_err(|e| e.to_string())?;
        if relative.components().next().and_then(|c| c.as_os_str().to_str()).map(|name| matches!(name.to_ascii_lowercase().as_str(), "assets" | "libraries" | "versions" | "logs" | "crash-reports" | "natives" | "webcache" | "runtime" | "cache")) == Some(true) { continue; }
        if file_type.is_dir() { export_instance_tree(root, &path, archive, options, prefix)?; }
        else if file_type.is_file() {
            let name = format!("{prefix}{}", relative.to_string_lossy().replace('\\', "/"));
            archive.start_file(name, options).map_err(|e| e.to_string())?;
            let mut input = fs::File::open(path).map_err(|e| e.to_string())?;
            std::io::copy(&mut input, archive).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

#[tauri::command]
pub(crate) fn export_instance_archive(app: tauri::AppHandle, instance_id: String, destination: String) -> Result<(), String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?;
    let minecraft = base.join(".minecraft");
    let file = fs::File::create(&destination).map_err(|e| format!("Exportdatei konnte nicht erstellt werden: {e}"))?;
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    archive.add_directory(".minecraft/", options).map_err(|e| e.to_string())?;
    archive.start_file("modhaven-instance.json", options).map_err(|e| e.to_string())?;
    archive.write_all(&manifest).map_err(|e| e.to_string())?;
    if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, ".minecraft/")?; }
    archive.finish().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub(crate) fn export_instance_pack(app: tauri::AppHandle, instance_id: String, destination: String, format: String) -> Result<(), String> {
    let base = instance_path(&app, &instance_id)?;
    let info: InstanceInfo = serde_json::from_slice(&fs::read(base.join("modhaven-instance.json")).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let minecraft = base.join(".minecraft");
    let file = fs::File::create(&destination).map_err(|e| format!("Exportdatei konnte nicht erstellt werden: {e}"))?;
    let mut archive = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    match format.as_str() {
        "modrinth" => {
            let mut dependencies = serde_json::Map::new();
            dependencies.insert("minecraft".into(), Value::String(info.version.clone()));
            let loader_key = match info.loader.to_lowercase().as_str() { "forge" => "forge", "neoforge" => "neoforge", "fabric" => "fabric-loader", "quilt" => "quilt-loader", _ => "" };
            if !loader_key.is_empty() && !info.loader_version.is_empty() { dependencies.insert(loader_key.into(), Value::String(info.loader_version.clone())); }
            let summary = info.author_memory_mb.map(|mb| format!("Modhaven export · Author recommended memory: {mb} MB")).unwrap_or_else(|| "Exported with Modhaven".into());
            let index = serde_json::json!({"formatVersion":1,"game":"minecraft","versionId":format!("{}-{}",safe_component(&info.name),safe_component(&info.version)),"name":info.name,"summary":summary,"files":[],"dependencies":dependencies});
            archive.start_file("modrinth.index.json", options).map_err(|e| e.to_string())?;
            archive.write_all(&serde_json::to_vec_pretty(&index).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, "overrides/")?; }
        }
        "curseforge" => {
            let mut mod_loaders = Vec::new();
            let loader = match info.loader.to_lowercase().as_str() { "forge" => "forge", "neoforge" => "neoforge", "fabric" => "fabric", "quilt" => "quilt", _ => "" };
            if !loader.is_empty() && !info.loader_version.is_empty() { mod_loaders.push(serde_json::json!({"id":format!("{loader}-{}",info.loader_version),"primary":true})); }
            let mut minecraft_manifest = serde_json::json!({"version":info.version,"modLoaders":mod_loaders});
            if let Some(recommended) = info.author_memory_mb { minecraft_manifest["recommendedRam"] = serde_json::json!(recommended); }
            let manifest = serde_json::json!({"minecraft":minecraft_manifest,"manifestType":"minecraftModpack","manifestVersion":1,"name":info.name,"version":"1.0.0","author":"Modhaven user","files":[],"overrides":"overrides"});
            archive.start_file("manifest.json", options).map_err(|e| e.to_string())?;
            archive.write_all(&serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
            if minecraft.exists() { export_instance_tree(&minecraft, &minecraft, &mut archive, options, "overrides/")?; }
        }
        _ => return Err("Unbekanntes Exportformat.".into()),
    }
    archive.finish().map_err(|e| e.to_string())?;
    Ok(())
}
