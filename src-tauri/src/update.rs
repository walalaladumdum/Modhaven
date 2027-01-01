//! Hinweis auf eine neuere veröffentlichte Version (GitHub-Releases). Es wird nichts heruntergeladen oder installiert.

use crate::*;

const RELEASES_API: &str = "https://api.github.com/repos/walalaladumdum/Modhaven/releases?per_page=30";
const RELEASE_PAGE: &str = "https://github.com/walalaladumdum/Modhaven/releases";

/// "v0.3.0" oder "0.3.0" als Zahlen; alles andere (z. B. "0.3.0-rc1") gilt nicht als Version.
fn version_numbers(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.trim().trim_start_matches('v').split('.').map(|part| part.parse::<u32>().ok());
    let numbers = [parts.next()??, parts.next()??, parts.next()??];
    if parts.next().is_some() { return None; }
    Some(numbers)
}

/// Die neuere Version, falls es eine gibt. Vorabversionen zählen mit (die bisherigen Releases sind so markiert), Entwürfe nicht.
#[tauri::command]
pub(crate) async fn check_for_update() -> Result<Option<String>, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let releases: Vec<Value> = client.get(RELEASES_API).send().await.and_then(|response| response.error_for_status()).map_err(|e| e.to_string())?
        .json().await.map_err(|e| e.to_string())?;
    let latest = releases.iter()
        .filter(|release| release.get("draft").and_then(Value::as_bool) != Some(true))
        .filter_map(|release| release.get("tag_name").and_then(Value::as_str))
        .filter_map(version_numbers)
        .max();
    let Some(current) = version_numbers(env!("CARGO_PKG_VERSION")) else { return Ok(None); };
    Ok(latest.filter(|latest| *latest > current).map(|[major, minor, patch]| format!("{major}.{minor}.{patch}")))
}

#[tauri::command]
pub(crate) fn open_release_page(app: tauri::AppHandle) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    app.opener().open_url(RELEASE_PAGE, None::<&str>).map_err(|e| format!("Download-Seite konnte nicht geöffnet werden: {e}"))
}
