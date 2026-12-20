//! Skins, Capes und Skin-Bibliothek.

use crate::*;

#[tauri::command]
pub(crate) async fn get_minecraft_cosmetics(app: tauri::AppHandle) -> Result<MinecraftCosmetics, String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    Ok(MinecraftCosmetics {
        skins: session.skins.into_iter().map(|skin| MinecraftSkin { id: skin.id, state: skin.state, url: skin.url, variant: skin.variant }).collect(),
        capes: session.capes.into_iter().map(|cape| MinecraftCape { id: cape.id, state: cape.state, url: cape.url, alias: cape.alias }).collect(),
    })
}

#[tauri::command]
pub(crate) async fn upload_minecraft_skin(app: tauri::AppHandle, skin_path: String, variant: String) -> Result<(), String> {
    let variant = variant.to_lowercase();
    if variant != "classic" && variant != "slim" { return Err("Bitte wähle das Steve- oder Alex-Modell aus.".into()); }
    let bytes = fs::read(&skin_path).map_err(|e| format!("Skin-Datei konnte nicht gelesen werden: {e}"))?;
    if bytes.len() > 2 * 1024 * 1024 { return Err("Die Skin-PNG darf höchstens 2 MB groß sein.".into()); }
    if bytes.len() < 24 || bytes.get(..8) != Some(&b"\x89PNG\r\n\x1a\n"[..]) { return Err("Bitte wähle eine gültige PNG-Skin-Datei aus.".into()); }
    let width = u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    if width != 64 || (height != 64 && height != 32) { return Err("Minecraft-Skins müssen 64 × 64 oder 64 × 32 Pixel groß sein.".into()); }
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    let boundary = format!("----ModhavenSkin{}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    let mut body = Vec::with_capacity(bytes.len() + 256);
    write!(body, "--{boundary}\r\nContent-Disposition: form-data; name=\"variant\"\r\n\r\n{variant}\r\n--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"skin.png\"\r\nContent-Type: image/png\r\n\r\n").map_err(|e| e.to_string())?;
    body.extend_from_slice(&bytes);
    write!(body, "\r\n--{boundary}--\r\n").map_err(|e| e.to_string())?;
    let response = reqwest::Client::new().post("https://api.minecraftservices.com/minecraft/profile/skins")
        .bearer_auth(session.access_token).header(reqwest::header::CONTENT_TYPE, format!("multipart/form-data; boundary={boundary}"))
        .body(body).send().await.map_err(|e| format!("Skin konnte nicht hochgeladen werden: {e}"))?;
    if !response.status().is_success() {
        return Err(match response.status().as_u16() {
            401 | 403 => "Minecraft hat die Skin-Änderung abgelehnt. Bitte prüfe die Anmeldung und versuche es erneut.".to_string(),
            status => format!("Minecraft konnte den Skin nicht speichern (HTTP {status})."),
        });
    }
    Ok(())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkinEntry { pub(crate) id: String, pub(crate) name: String, pub(crate) variant: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SkinLibraryItem { pub(crate) id: String, pub(crate) name: String, pub(crate) variant: String, pub(crate) data_url: String }

pub(crate) fn skin_library_dir(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let dir = modhaven_config_dir(app)?.join("skins");
    fs::create_dir_all(&dir).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))?;
    Ok(dir)
}

pub(crate) fn skin_library_read(app: &tauri::AppHandle) -> Result<Vec<SkinEntry>, String> {
    let file = skin_library_dir(app)?.join("library.json");
    Ok(fs::read(&file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default())
}

pub(crate) fn skin_library_write(app: &tauri::AppHandle, entries: &[SkinEntry]) -> Result<(), String> {
    let file = skin_library_dir(app)?.join("library.json");
    fs::write(file, serde_json::to_vec_pretty(entries).map_err(|e| e.to_string())?).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))
}

pub(crate) fn skin_clean_name(name: &str, fallback: &str) -> String {
    let cleaned: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    let cleaned = cleaned.trim().to_string();
    if cleaned.is_empty() { fallback.to_string() } else { cleaned }
}

pub(crate) fn skin_valid_variant(variant: &str) -> Result<String, String> {
    let variant = variant.to_lowercase();
    if variant == "classic" || variant == "slim" { Ok(variant) } else { Err("Bitte wähle das Steve- oder Alex-Modell aus.".into()) }
}

pub(crate) fn skin_validate_png(bytes: &[u8]) -> Result<(), String> {
    if bytes.len() > 2 * 1024 * 1024 { return Err("Die Skin-PNG darf höchstens 2 MB groß sein.".into()); }
    if bytes.len() < 24 || bytes.get(..8) != Some(&b"\x89PNG\r\n\x1a\n"[..]) { return Err("Bitte wähle eine gültige PNG-Skin-Datei aus.".into()); }
    let width = u32::from_be_bytes(bytes[16..20].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().map_err(|_| "Ungültige PNG-Datei.")?);
    if width != 64 || (height != 64 && height != 32) { return Err("Minecraft-Skins müssen 64 × 64 oder 64 × 32 Pixel groß sein.".into()); }
    Ok(())
}

pub(crate) fn skin_id_ok(id: &str) -> bool { !id.is_empty() && id.len() <= 40 && id.chars().all(|c| c.is_ascii_alphanumeric()) }

pub(crate) fn skin_item(dir: &Path, entry: &SkinEntry) -> Option<SkinLibraryItem> {
    let bytes = fs::read(dir.join(format!("{}.png", entry.id))).ok()?;
    Some(SkinLibraryItem { id: entry.id.clone(), name: entry.name.clone(), variant: entry.variant.clone(), data_url: format!("data:image/png;base64,{}", encode_base64(&bytes)) })
}

pub(crate) fn skin_store(app: &tauri::AppHandle, bytes: Vec<u8>, name: &str, fallback: &str, variant: &str) -> Result<SkinLibraryItem, String> {
    skin_validate_png(&bytes)?;
    let variant = skin_valid_variant(variant)?;
    let dir = skin_library_dir(app)?;
    let mut entries = skin_library_read(app)?;
    for entry in &entries {
        if entry.variant == variant {
            if let Ok(existing) = fs::read(dir.join(format!("{}.png", entry.id))) {
                if existing == bytes { return skin_item(&dir, entry).ok_or_else(|| "Skin konnte nicht gelesen werden.".to_string()); }
            }
        }
    }
    let id = format!("{:x}", SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos());
    fs::write(dir.join(format!("{id}.png")), &bytes).map_err(|e| format!("Skin-Bibliothek konnte nicht gespeichert werden: {e}"))?;
    let entry = SkinEntry { id, name: skin_clean_name(name, fallback), variant };
    entries.push(entry.clone());
    skin_library_write(app, &entries)?;
    skin_item(&dir, &entry).ok_or_else(|| "Skin konnte nicht gelesen werden.".to_string())
}

#[tauri::command]
pub(crate) fn skin_library_list(app: tauri::AppHandle) -> Result<Vec<SkinLibraryItem>, String> {
    let dir = skin_library_dir(&app)?;
    Ok(skin_library_read(&app)?.iter().filter_map(|entry| skin_item(&dir, entry)).collect())
}

#[tauri::command]
pub(crate) fn skin_library_add(app: tauri::AppHandle, path: String, name: String, variant: String) -> Result<SkinLibraryItem, String> {
    let bytes = fs::read(&path).map_err(|e| format!("Skin-Datei konnte nicht gelesen werden: {e}"))?;
    let fallback = Path::new(&path).file_stem().and_then(|s| s.to_str()).unwrap_or("Skin").to_string();
    skin_store(&app, bytes, &name, &fallback, &variant)
}

#[tauri::command]
pub(crate) async fn skin_library_add_current(app: tauri::AppHandle, url: String, name: String, variant: String) -> Result<SkinLibraryItem, String> {
    let url = url.replacen("http://", "https://", 1);
    if !url.starts_with("https://textures.minecraft.net/") { return Err("Der Skin-Download ist nur von textures.minecraft.net erlaubt.".into()); }
    let response = reqwest::Client::new().get(&url).send().await.map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?
        .error_for_status().map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?;
    let bytes = response.bytes().await.map_err(|e| format!("Skin konnte nicht heruntergeladen werden: {e}"))?.to_vec();
    skin_store(&app, bytes, &name, "Aktueller Skin", &variant)
}

#[tauri::command]
pub(crate) fn skin_library_rename(app: tauri::AppHandle, id: String, name: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let mut entries = skin_library_read(&app)?;
    let entry = entries.iter_mut().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    entry.name = skin_clean_name(&name, &entry.name);
    skin_library_write(&app, &entries)
}

#[tauri::command]
pub(crate) fn skin_library_set_variant(app: tauri::AppHandle, id: String, variant: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let variant = skin_valid_variant(&variant)?;
    let mut entries = skin_library_read(&app)?;
    let entry = entries.iter_mut().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    entry.variant = variant;
    skin_library_write(&app, &entries)
}

#[tauri::command]
pub(crate) fn skin_library_delete(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let mut entries = skin_library_read(&app)?;
    entries.retain(|e| e.id != id);
    skin_library_write(&app, &entries)?;
    let _ = fs::remove_file(skin_library_dir(&app)?.join(format!("{id}.png")));
    Ok(())
}

#[tauri::command]
pub(crate) async fn skin_library_apply(app: tauri::AppHandle, id: String) -> Result<(), String> {
    if !skin_id_ok(&id) { return Err("Ungültige Skin-ID.".into()); }
    let entry = skin_library_read(&app)?.into_iter().find(|e| e.id == id).ok_or("Der Skin wurde in der Bibliothek nicht gefunden.")?;
    let path = skin_library_dir(&app)?.join(format!("{}.png", entry.id));
    upload_minecraft_skin(app, path.to_string_lossy().to_string(), entry.variant).await
}

#[tauri::command]
pub(crate) async fn select_minecraft_cape(app: tauri::AppHandle, cape_id: String) -> Result<(), String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    if !session.capes.iter().any(|cape| cape.id == cape_id) { return Err("Dieses Cape gehört nicht zu diesem Minecraft-Konto.".into()); }
    let response = reqwest::Client::new().put("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(session.access_token).json(&serde_json::json!({"capeId": cape_id})).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Err(format!("Minecraft konnte das Cape nicht aktivieren (HTTP {}).", response.status().as_u16())); }
    Ok(())
}

#[tauri::command]
pub(crate) async fn hide_minecraft_cape(app: tauri::AppHandle) -> Result<(), String> {
    let session = tauri::async_runtime::spawn_blocking(move || refresh_minecraft_session(&app)).await.map_err(|e| e.to_string())??;
    let response = reqwest::Client::new().delete("https://api.minecraftservices.com/minecraft/profile/capes/active")
        .bearer_auth(session.access_token).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Err(format!("Minecraft konnte das Cape nicht ausblenden (HTTP {}).", response.status().as_u16())); }
    Ok(())
}
