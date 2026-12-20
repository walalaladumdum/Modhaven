//! Arbeitsspeicher: Systemspeicher, Empfehlungen für Modpacks.

use crate::*;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct SystemMemory { pub(crate) total_mb: u64, pub(crate) recommended_mb: u32, pub(crate) safe_max_mb: u32 }

#[cfg(target_os = "windows")]
pub(crate) fn total_physical_memory_bytes() -> Option<u64> {
    #[repr(C)]
    struct MemoryStatusEx { length: u32, memory_load: u32, total_phys: u64, avail_phys: u64, total_page_file: u64, avail_page_file: u64, total_virtual: u64, avail_virtual: u64, avail_extended_virtual: u64 }
    #[link(name = "kernel32")]
    unsafe extern "system" { fn GlobalMemoryStatusEx(status: *mut MemoryStatusEx) -> i32; }
    let mut status = MemoryStatusEx { length: std::mem::size_of::<MemoryStatusEx>() as u32, memory_load: 0, total_phys: 0, avail_phys: 0, total_page_file: 0, avail_page_file: 0, total_virtual: 0, avail_virtual: 0, avail_extended_virtual: 0 };
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then_some(status.total_phys)
}

#[cfg(target_os = "linux")]
pub(crate) fn total_physical_memory_bytes() -> Option<u64> {
    let meminfo = fs::read_to_string("/proc/meminfo").ok()?;
    let line = meminfo.lines().find(|line| line.starts_with("MemTotal:"))?;
    line.split_whitespace().nth(1)?.parse::<u64>().ok()?.checked_mul(1024)
}

#[cfg(target_os = "macos")]
pub(crate) fn total_physical_memory_bytes() -> Option<u64> {
    use std::ffi::CString;
    let name = CString::new("hw.memsize").ok()?;
    let mut bytes = 0u64; let mut size = std::mem::size_of::<u64>();
    unsafe extern "C" { fn sysctlbyname(name: *const i8, oldp: *mut u8, oldlenp: *mut usize, newp: *mut u8, newlen: usize) -> i32; }
    (unsafe { sysctlbyname(name.as_ptr(), (&mut bytes as *mut u64).cast(), &mut size, std::ptr::null_mut(), 0) } == 0).then_some(bytes)
}

#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
pub(crate) fn total_physical_memory_bytes() -> Option<u64> { None }

pub(crate) fn recommended_memory_mb(total_mb: u64) -> u32 {
    4096u64.min(safe_memory_limit_mb(total_mb) as u64).max(1024) as u32
}

#[allow(dead_code)]
pub(crate) fn memory_for_mods_mb(mods: usize) -> u32 {
    match mods {
        0..=10 => 3072,
        11..=40 => 4096,
        41..=90 => 5120,
        91..=150 => 6144,
        151..=250 => 7168,
        _ => 8192,
    }
}

pub(crate) fn safe_memory_limit_mb(total_mb: u64) -> u32 {
    total_mb.saturating_sub(2048).min(total_mb.saturating_mul(3) / 4).max(1024) as u32
}

/// Uebernimmt die Autor-Empfehlung als maximalen Arbeitsspeicher (nie niedriger als der aktuelle Wert).
pub(crate) fn apply_author_memory(info: &mut InstanceInfo, recommended_mb: u32) {
    let safe = get_system_memory().safe_max_mb;
    let wanted = recommended_mb.min(safe).max(1024);
    if wanted > info.max_memory_mb { info.max_memory_mb = wanted; }
}

#[tauri::command]
pub(crate) fn get_system_memory() -> SystemMemory {
    let total_mb = total_physical_memory_bytes().unwrap_or(8 * 1024 * 1024 * 1024) / (1024 * 1024);
    SystemMemory { total_mb, recommended_mb: recommended_memory_mb(total_mb), safe_max_mb: safe_memory_limit_mb(total_mb) }
}

pub(crate) fn parse_author_memory_mb(description: &str) -> Option<u32> {
    let lower = description.to_lowercase();
    let labels = ["recommended memory allocation", "recommended memory", "recommended ram", "memory recommendation", "ram recommendation", "recommended:"];
    for label in labels {
        let Some(at) = lower.find(label) else { continue; };
        let tail = lower[at + label.len()..].chars().take(100).collect::<String>();
        let Some(start) = tail.find(|c: char| c.is_ascii_digit()) else { continue; };
        let number_end = tail[start..].find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')).map(|i| start + i).unwrap_or(tail.len());
        let Ok(value) = tail[start..number_end].replace(',', ".").parse::<f64>() else { continue; };
        let unit = tail[number_end..].trim_start();
        let mb = if unit.starts_with("gb") || unit.starts_with('g') { value * 1024.0 }
            else if unit.starts_with("mb") || unit.starts_with('m') { value }
            else { continue; };
        let result = mb.round() as u32;
        if (512..=65536).contains(&result) { return Some(result); }
    }
    None
}

pub(crate) fn curseforge_manifest_memory_mb(manifest: &Value) -> Option<u32> {
    let mb = manifest.get("minecraft")?.get("recommendedRam")?.as_u64()?;
    (512..=65536).contains(&mb).then_some(mb as u32)
}

pub(crate) async fn get_author_memory_recommendation(client: &reqwest::Client, pack: &Pack, key: &str) -> Option<u32> {
    if let Some(value) = parse_author_memory_mb(&pack.description) { return Some(value); }
    let body = if pack.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}", pack.id)).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        text(&data, "body")
    } else if pack.source == "CurseForge" && !key.trim().is_empty() {
        let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/description", pack.id)).header("x-api-key", key).send().await.ok()?.error_for_status().ok()?.json().await.ok()?;
        data.get("data").and_then(Value::as_str).unwrap_or_default().to_string()
    } else { String::new() };
    parse_author_memory_mb(&body)
}

#[tauri::command]
pub(crate) async fn get_pack_memory_recommendation(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<u32>, String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if let Some(value) = info.author_memory_mb { return Ok(Some(value)); }
    if !["CurseForge", "Modrinth"].contains(&info.source.as_str()) || info.project_id.is_empty() { return Ok(None); }
    let pack = Pack { source:info.source.clone(), id:info.project_id.clone(), slug:String::new(), title:info.name.clone(), description:String::new(), icon:String::new(), url:String::new(), downloads:0, version:info.version.clone(), loader:info.loader.clone(), score:0 };
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (memory recommendation)").build().map_err(|e| e.to_string())?;
    let recommendation = get_author_memory_recommendation(&client, &pack, &curseforge_key).await;
    if let Some(value) = recommendation {
        info.author_memory_mb = Some(value);
        apply_author_memory(&mut info, value);
        fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    }
    Ok(recommendation)
}
