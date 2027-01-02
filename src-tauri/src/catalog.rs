//! Suche und Metadaten bei Modrinth und CurseForge.

use crate::*;

#[tauri::command]
pub(crate) async fn get_curseforge_pack(addon_id: String, curseforge_key: String) -> Result<Pack, String> {
    if curseforge_key.trim().is_empty() { return Err("Hinterlege zuerst deinen CurseForge-API-Key in den Einstellungen.".into()); }
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let response: Value = client.get(format!("https://api.curseforge.com/v1/mods/{addon_id}")).header("x-api-key", curseforge_key.trim()).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let hit = response.get("data").ok_or("CurseForge hat keine Daten geliefert.")?;
    if hit.get("classId").and_then(Value::as_u64) != Some(4471) { return Err("Dieser Link gehört nicht zu einem Modpack.".into()); }
    let index = hit.get("latestFilesIndexes").and_then(Value::as_array).and_then(|a| a.first()).cloned().unwrap_or(Value::Null);
    let loader = match index.get("modLoader").and_then(Value::as_u64).unwrap_or_default() { 1 => "Forge", 4 => "Fabric", 5 => "Quilt", 6 => "NeoForge", _ => "" }.to_string();
    Ok(Pack {
        source: "CurseForge".into(),
        id: addon_id,
        slug: text(hit, "slug"),
        title: text(hit, "name"),
        description: text(hit, "summary"),
        icon: text(hit.get("logo").unwrap_or(&Value::Null), "url"),
        url: text(hit.get("links").unwrap_or(&Value::Null), "websiteUrl"),
        downloads: number(hit, "downloadCount"),
        version: text(&index, "gameVersion"),
        loader,
        score: number(hit, "downloadCount"),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModrinthTarget { pub(crate) kind: String, pub(crate) pack: Pack }

/// Schlägt ein Modrinth-Projekt aus einem modrinth://-Link nach (Art: mod, modpack, resourcepack, shader, …).
#[tauri::command]
pub(crate) async fn get_modrinth_project(slug: String) -> Result<ModrinthTarget, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let project: Value = client.get(format!("https://api.modrinth.com/v2/project/{slug}")).send().await.map_err(|e| format!("Modrinth: {e}"))?
        .error_for_status().map_err(|e| format!("Modrinth: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let kind = text(&project, "project_type");
    let slug = text(&project, "slug");
    Ok(ModrinthTarget {
        pack: Pack {
            source: "Modrinth".into(),
            id: text(&project, "id"),
            slug: slug.clone(),
            title: text(&project, "title"),
            description: text(&project, "description"),
            icon: text(&project, "icon_url"),
            url: format!("https://modrinth.com/{kind}/{slug}"),
            downloads: number(&project, "downloads"),
            version: project.get("game_versions").and_then(Value::as_array).and_then(|a| a.last()).and_then(Value::as_str).unwrap_or_default().to_string(),
            loader: String::new(),
            score: number(&project, "downloads"),
        },
        kind,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PackStats { pub(crate) mod_count: u32, pub(crate) mods_bytes: u64, pub(crate) overrides_bytes: u64 }

/// Liest die Mod-Liste eines Modpack-Archivs und ermittelt Anzahl und Gesamtgröße.
/// (Die Archivdatei selbst ist klein, die Mods stehen nur als Links darin.)
#[tauri::command]
pub(crate) async fn get_pack_stats(pack: Pack, selected_id: String, curseforge_key: String) -> Result<PackStats, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let url = pack_archive_url(&client, &pack, &curseforge_key, &selected_id).await?;
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
    if response.content_length().is_some_and(|len| len > 250 * 1024 * 1024) {
        return Err("Das Pack-Archiv ist zu groß für eine schnelle Vorschau.".into());
    }
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Pack-Archiv ist ungültig: {e}"))?;

    let mut mod_count = 0u32;
    let mut mods_bytes = 0u64;
    let mut file_ids: Vec<u64> = Vec::new();
    let mut overrides_dirs = vec!["overrides/".to_string(), "client-overrides/".to_string()];

    if pack.source == "Modrinth" {
        let index: Value = {
            let file = archive.by_name("modrinth.index.json").map_err(|_| "Das Archiv enthält keine lesbare Mod-Liste.".to_string())?;
            serde_json::from_reader(file).map_err(|e| e.to_string())?
        };
        for file in index.get("files").and_then(Value::as_array).into_iter().flatten() {
            let client_side = file.get("env").and_then(|e| e.get("client")).and_then(Value::as_str);
            if client_side == Some("unsupported") { continue; }
            mod_count += 1;
            mods_bytes = mods_bytes.saturating_add(file.get("fileSize").and_then(Value::as_u64).unwrap_or(0));
        }
    } else {
        let manifest: Value = {
            let file = archive.by_name("manifest.json").map_err(|_| "Das Archiv enthält keine lesbare Mod-Liste.".to_string())?;
            serde_json::from_reader(file).map_err(|e| e.to_string())?
        };
        let folder = manifest.get("overrides").and_then(Value::as_str).unwrap_or("overrides").trim_matches('/').to_string();
        overrides_dirs = vec![format!("{folder}/")];
        for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
            if let Some(id) = file.get("fileID").and_then(Value::as_u64) { file_ids.push(id); }
        }
        mod_count = file_ids.len() as u32;
        for chunk in file_ids.chunks(400) {
            let response: Value = client.post("https://api.curseforge.com/v1/mods/files")
                .header("x-api-key", curseforge_key.trim())
                .json(&serde_json::json!({ "fileIds": chunk }))
                .send().await.map_err(|e| format!("CurseForge: {e}"))?
                .error_for_status().map_err(|e| format!("CurseForge: {e}"))?
                .json().await.map_err(|e| format!("CurseForge: {e}"))?;
            for file in response.get("data").and_then(Value::as_array).into_iter().flatten() {
                mods_bytes = mods_bytes.saturating_add(file.get("fileLength").and_then(Value::as_u64).unwrap_or(0));
            }
        }
    }

    let mut overrides_bytes = 0u64;
    for index in 0..archive.len() {
        if let Ok(entry) = archive.by_index_raw(index) {
            if entry.is_file() && overrides_dirs.iter().any(|dir| entry.name().starts_with(dir.as_str())) {
                overrides_bytes = overrides_bytes.saturating_add(entry.size());
            }
        }
    }
    Ok(PackStats { mod_count, mods_bytes, overrides_bytes })
}

pub(crate) fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

pub(crate) fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

/// Tage seit 1970 aus einem Datum wie "2025-03-14T12:00:00Z".
pub(crate) fn iso_days(value: &str) -> Option<i64> {
    let year: i64 = value.get(0..4)?.parse().ok()?;
    let month: i64 = value.get(5..7)?.parse().ok()?;
    let day: i64 = value.get(8..10)?.parse().ok()?;
    let year = if month <= 2 { year - 1 } else { year };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let year_of_era = year - era * 400;
    let month_index = (month + 9) % 12;
    let day_of_year = (153 * month_index + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    Some(era * 146_097 + day_of_era - 719_468)
}

pub(crate) fn today_days() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| (d.as_secs() / 86_400) as i64).unwrap_or(0)
}

/// "Aktuell beliebt": durchschnittliche Downloads pro Tag seit der Veröffentlichung.
/// Alte Giganten verlieren dadurch gegenüber Packs, die gerade stark wachsen.
pub(crate) fn trend_score(hit: &Value) -> u64 {
    let age = iso_days(&text(hit, "date_created")).map(|d| (today_days() - d).max(0)).unwrap_or(365) as u64;
    number(hit, "downloads").saturating_mul(100) / (age + 30)
}

pub(crate) fn updated_within(hit: &Value, days: i64) -> bool {
    iso_days(&text(hit, "date_modified")).map(|d| today_days() - d <= days).unwrap_or(false)
}

/// Gemeinsame Modpack-Kategorien: (Schlüssel, Modrinth, CurseForge-Name ohne Sonderzeichen). Leer = beim Anbieter nicht vorhanden.
const PACK_CATEGORIES: [(&str, &str, &str); 10] = [
    ("adventure", "adventure", "adventureandrpg"), ("quests", "quests", "quests"), ("magic", "magic", "magic"), ("tech", "technology", "tech"),
    ("combat", "combat", "combatpvp"), ("multiplayer", "multiplayer", "multiplayer"), ("skyblock", "", "skyblock"), ("hardcore", "challenging", "hardcore"),
    ("light", "lightweight", "smalllight"), ("large", "kitchen-sink", "extralarge"),
];

/// CurseForge-Nummer einer Modpack-Kategorie; die Liste wird einmal pro Programmstart abgefragt.
async fn curseforge_category_id(client: &reqwest::Client, key: &str, wanted: &str) -> Result<Option<String>, String> {
    static CACHE: OnceLock<Vec<(String, String)>> = OnceLock::new();
    if CACHE.get().is_none() {
        let response: Value = client.get("https://api.curseforge.com/v1/categories").header("x-api-key", key).query(&[("gameId", "432"), ("classId", "4471")])
            .send().await.and_then(|r| r.error_for_status()).map_err(|e| format!("CurseForge: {e}"))?
            .json().await.map_err(|e| format!("CurseForge: {e}"))?;
        let list: Vec<(String, String)> = response.get("data").and_then(Value::as_array).into_iter().flatten().map(|item| {
            let name: String = text(item, "name").chars().filter(char::is_ascii_alphanumeric).collect::<String>().to_ascii_lowercase();
            (name, item.get("id").map(Value::to_string).unwrap_or_default())
        }).collect();
        if !list.is_empty() { let _ = CACHE.set(list); }
    }
    Ok(CACHE.get().and_then(|list| list.iter().find(|(name, _)| name == wanted).map(|(_, id)| id.clone())))
}

pub(crate) async fn search_modrinth(query: &str, version: &str, loader: &str, category: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder()
        .user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (modpack launcher)"))
        .build()
        .map_err(|e| e.to_string())?;
    let mut facets = vec![vec![format!("project_type:{project_type}")]];
    if !version.is_empty() { facets.push(vec![format!("versions:{version}")]); }
    if !loader.is_empty() && project_type == "mod" { facets.push(vec![format!("categories:{loader}")]); }
    for wanted in category.split(',').filter(|key| !key.is_empty()) {
        // Jede Kategorie als eigene Facette: UND. Fehlt eine bei Modrinth, kann kein Pack alle erfüllen.
        match PACK_CATEGORIES.iter().find(|entry| entry.0 == wanted) {
            Some((_, name, _)) if !name.is_empty() => facets.push(vec![format!("categories:{name}")]),
            _ => return Ok(Vec::new()),
        }
    }
    let facets = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    // Ohne Suchbegriff und bei Modpacks: "aktuell beliebt" statt "alle Zeit".
    // Modrinth hat keinen Trend-Index, deshalb werden mehrere Listen gemischt und selbst bewertet.
    let trending = query.is_empty() && project_type == "modpack";
    let indexes: Vec<(&str, &str)> = if trending {
        vec![("downloads", "100"), ("follows", "100"), ("newest", "100")]
    } else {
        vec![(if query.is_empty() { "downloads" } else { "relevance" }, "40")]
    };
    let fetches = indexes.iter().map(|(index, limit)| {
        let mut request = client.get("https://api.modrinth.com/v2/search")
            .query(&[("limit", *limit), ("index", *index), ("facets", facets.as_str())]);
        if !query.is_empty() { request = request.query(&[("query", query)]); }
        async move {
            let response: Value = request.send().await.map_err(|e| format!("Modrinth: {e}"))?
                .error_for_status().map_err(|e| format!("Modrinth: {e}"))?
                .json().await.map_err(|e| format!("Modrinth: {e}"))?;
            Ok::<Vec<Value>, String>(response.get("hits").and_then(Value::as_array).cloned().unwrap_or_default())
        }
    });
    let mut hits: Vec<Value> = Vec::new();
    let mut first_error: Option<String> = None;
    let mut seen_ids: HashSet<String> = HashSet::new();
    for result in futures_util::future::join_all(fetches).await {
        match result {
            Ok(list) => for hit in list { if seen_ids.insert(text(&hit, "project_id")) { hits.push(hit); } },
            Err(error) => { if first_error.is_none() { first_error = Some(error); } }
        }
    }
    if hits.is_empty() { if let Some(error) = first_error { return Err(error); } }
    if trending {
        // Nur Packs, die in den letzten 120 Tagen aktualisiert wurden (sonst alle, falls zu wenige übrig bleiben)
        let fresh: Vec<Value> = hits.iter().filter(|hit| updated_within(hit, 120)).cloned().collect();
        if fresh.len() >= 10 { hits = fresh; }
        hits.sort_by_key(|hit| std::cmp::Reverse(trend_score(hit)));
        hits.truncate(40);
    }
    let packs: Vec<Pack> = hits.iter().map(|hit| {
        Pack {
            source: "Modrinth".into(),
            id: text(hit, "project_id"),
            slug: text(hit, "slug"),
            title: text(hit, "title"),
            description: text(hit, "description"),
            icon: text(hit, "icon_url"),
            url: format!("https://modrinth.com/{}/{}", project_type, text(hit, "slug")),
            downloads: number(hit, "downloads"),
            version: hit.get("versions").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str).unwrap_or_default().to_string(),
            loader: String::new(),
            score: if trending { trend_score(hit) } else { number(hit, "follows") },
        }
    }).collect();

    // Modrinth's search result contains game versions, but loader names live on project versions.
    // Fill the visible pack metadata from the latest version records in a small concurrent batch.
    let details = stream::iter(packs.into_iter().map(|mut pack| {
        let client = client.clone();
        let requested_version = version.to_string();
        async move {
            let endpoint = format!("https://api.modrinth.com/v2/project/{}/version", pack.id);
            if let Ok(response) = client.get(endpoint).send().await {
                if response.status().is_success() {
                    if let Ok(versions) = response.json::<Value>().await {
                        if let Some(records) = versions.as_array() {
                            let selected = records.iter().find(|record| {
                                record.get("game_versions").and_then(Value::as_array).map(|items| items.iter().any(|v| v.as_str() == Some(requested_version.as_str()))).unwrap_or(false)
                            }).or_else(|| records.first());
                            if let Some(record) = selected {
                                if let Some(loaders) = record.get("loaders").and_then(Value::as_array) {
                                    pack.loader = loaders.iter().filter_map(Value::as_str).map(|loader| match loader {
                                        "neoforge" => "NeoForge", "forge" => "Forge", "fabric" => "Fabric", "quilt" => "Quilt", other => other,
                                    }).collect::<Vec<_>>().join(" · ");
                                }
                                if let Some(versions) = record.get("game_versions").and_then(Value::as_array) {
                                    let chosen = versions.iter().filter_map(Value::as_str).find(|v| !requested_version.is_empty() && *v == requested_version).or_else(|| versions.first().and_then(Value::as_str));
                                    if let Some(chosen) = chosen { pack.version = chosen.to_string(); }
                                }
                            }
                        }
                    }
                }
            }
            pack
        }
    })).buffer_unordered(6).collect::<Vec<_>>().await;
    let mut details = details;
    if trending { details.sort_by(|a, b| b.score.cmp(&a.score)); }
    Ok(details)
}

pub(crate) async fn search_curseforge(query: &str, version: &str, loader: &str, category: &str, key: &str, class_id: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    if key.trim().is_empty() { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let mut request = client.get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", key)
        .query(&[("gameId", "432"), ("classId", class_id), ("pageSize", "40"), ("sortField", "2"), ("sortOrder", "desc")]);
    if !query.is_empty() { request = request.query(&[("searchFilter", query)]); }
    if !version.is_empty() { request = request.query(&[("gameVersion", version)]); }
    let loader_id = match loader { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
    if let Some(id) = loader_id { request = request.query(&[("modLoaderType", id)]); }
    let mut category_ids: Vec<u64> = Vec::new();
    for wanted in category.split(',').filter(|key| !key.is_empty()) {
        let Some((_, _, name)) = PACK_CATEGORIES.iter().find(|entry| entry.0 == wanted) else { return Ok(Vec::new()); };
        let Some(id) = curseforge_category_id(&client, key, name).await?.and_then(|id| id.parse().ok()) else { return Ok(Vec::new()); };
        category_ids.push(id);
    }
    if !category_ids.is_empty() {
        request = request.query(&[("categoryIds", format!("[{}]", category_ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",")))]);
    }
    // Bei mehreren Kategorien selbst auf "alle erfüllt" prüfen und notfalls weitere Seiten holen,
    // unabhängig davon, wie CurseForge die Liste kombiniert.
    let pages = if category_ids.len() > 1 { 5 } else { 1 };
    let mut hits: Vec<Value> = Vec::new();
    for page in 0..pages {
        let mut paged = request.try_clone().ok_or("CurseForge: Anfrage konnte nicht wiederholt werden.")?;
        if page > 0 { paged = paged.query(&[("index", (page * 40).to_string())]); }
        let response: Value = paged.send().await.map_err(|e| format!("CurseForge: {e}"))?
            .error_for_status().map_err(|e| format!("CurseForge: {e}"))?
            .json().await.map_err(|e| format!("CurseForge: {e}"))?;
        let list = response.get("data").and_then(Value::as_array).cloned().unwrap_or_default();
        let full_page = list.len() >= 40;
        hits.extend(list.into_iter().filter(|hit| category_ids.iter().all(|wanted| {
            hit.get("categories").and_then(Value::as_array).is_some_and(|own| own.iter().any(|c| c.get("id").and_then(Value::as_u64) == Some(*wanted)))
        })));
        if !full_page || hits.len() >= 40 { break; }
    }
    hits.truncate(40);
    let packs = hits.iter().map(|hit| {
        let logo = hit.get("logo").unwrap_or(&Value::Null);
        let latest_index = hit.get("latestFilesIndexes").and_then(Value::as_array).and_then(|a| a.first()).unwrap_or(&Value::Null);
        let version_name = text(latest_index, "gameVersion");
        let loader_name = match latest_index.get("modLoader").and_then(Value::as_u64).unwrap_or_default() {
            1 => "Forge", 4 => "Fabric", 5 => "Quilt", 6 => "NeoForge", _ => "",
        }.to_string();
        Pack {
            source: "CurseForge".into(),
            id: hit.get("id").map(Value::to_string).unwrap_or_default(),
            slug: text(hit, "slug"),
            title: text(hit, "name"),
            description: text(hit, "summary"),
            icon: text(logo, "url"),
            url: format!("https://www.curseforge.com/minecraft/{}/{}", project_type, text(hit, "slug")),
            downloads: number(hit, "downloadCount"),
            version: version_name,
            loader: loader_name,
            score: number(hit, "downloadCount"),
        }
    }).collect();
    Ok(packs)
}

pub(crate) fn title_rank(title: &str, query: &str) -> Option<i32> {
    let title = title.to_lowercase();
    let query = query.to_lowercase();
    if query.is_empty() { return Some(0); }
    if title == query { return Some(10_000); }
    if title.starts_with(&query) { return Some(8_000); }
    if title.contains(&query) { return Some(6_500); }
    let words: Vec<&str> = query.split_whitespace().filter(|w| w.chars().count() > 1).collect();
    if words.is_empty() { return None; }
    let matches = words.iter().filter(|word| title.contains(**word)).count();
    if matches * 5 < words.len() * 3 { return None; }
    Some(matches as i32 * 100 - (title.len() as i32 - query.len() as i32).abs())
}

#[tauri::command]
pub(crate) async fn search_packs(query: String, version: String, loader: String, category: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, &category, "modpack"),
        search_curseforge(&query, &version, &loader, &category, &curseforge_key, "4471", "modpacks")
    );
    let mut packs = Vec::new();
    if let Ok(items) = modrinth { packs.extend(items); }
    if let Ok(items) = curseforge { packs.extend(items); }
    if packs.is_empty() && !query.is_empty() { return Err("Die Suche lieferte keine Ergebnisse. Prüfe Verbindung und CurseForge-Key.".into()); }
    packs.retain(|p| title_rank(&p.title, &query).is_some());
    if query.is_empty() {
        // Ohne Suchbegriff: aktuell beliebte Packs. Modrinth ist nach Trend sortiert, CurseForge nach seiner
        // eigenen Beliebtheit (sortField 2); beide Listen werden abwechselnd gemischt.
        let (modrinth_packs, curseforge_packs): (Vec<Pack>, Vec<Pack>) = packs.into_iter().partition(|p| p.source == "Modrinth");
        let mut merged = Vec::with_capacity(modrinth_packs.len() + curseforge_packs.len());
        let (mut from_modrinth, mut from_curseforge) = (modrinth_packs.into_iter(), curseforge_packs.into_iter());
        loop {
            let (a, b) = (from_modrinth.next(), from_curseforge.next());
            if a.is_none() && b.is_none() { break; }
            merged.extend(a);
            merged.extend(b);
        }
        return Ok(merged);
    }
    packs.sort_by(|a, b| {
        let ar = title_rank(&a.title, &query).unwrap_or_default();
        let br = title_rank(&b.title, &query).unwrap_or_default();
        br.cmp(&ar).then_with(|| b.downloads.cmp(&a.downloads))
    });
    Ok(packs)
}

#[tauri::command]
pub(crate) async fn search_mods(query: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, "", "mod"),
        search_curseforge(&query, &version, &loader, "", &curseforge_key, "6", "mc-mods")
    );
    let mut mods = Vec::new();
    if let Ok(items) = modrinth { mods.extend(items); }
    if let Ok(items) = curseforge { mods.extend(items); }
    mods.retain(|item| title_rank(&item.title, &query).is_some());
    mods.sort_by(|a, b| title_rank(&b.title, &query).unwrap_or_default().cmp(&title_rank(&a.title, &query).unwrap_or_default()).then_with(|| b.downloads.cmp(&a.downloads)));
    if mods.is_empty() && !query.is_empty() { return Err("Keine passenden Mods gefunden. Prüfe Verbindung und CurseForge-Key.".into()); }
    Ok(mods)
}

#[tauri::command]
pub(crate) async fn search_assets(query: String, version: String, asset_type: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (project_type, class_id, route) = match asset_type.as_str() {
        "resourcepack" => ("resourcepack", "12", "texture-packs"),
        "shader" => ("shader", "6552", "shaders"),
        _ => return Err("Unbekannter Inhaltstyp.".into()),
    };
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, "", "", project_type),
        search_curseforge(&query, &version, "", "", &curseforge_key, class_id, route)
    );
    let mut results = Vec::new();
    if let Ok(items) = modrinth { results.extend(items); }
    if let Ok(items) = curseforge { results.extend(items); }
    results.retain(|item| title_rank(&item.title, &query).is_some());
    results.sort_by(|a, b| title_rank(&b.title, &query).unwrap_or_default().cmp(&title_rank(&a.title, &query).unwrap_or_default()).then_with(|| b.downloads.cmp(&a.downloads)));
    if results.is_empty() && !query.is_empty() { return Err("Keine passenden Einträge gefunden. Prüfe Verbindung und CurseForge-Key.".into()); }
    Ok(results)
}

#[tauri::command]
pub(crate) async fn get_minecraft_versions() -> Result<Vec<MinecraftRelease>, String> {
    let response: Value = reqwest::Client::new().get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(response.get("versions").and_then(Value::as_array).into_iter().flatten().filter(|v| text(v,"type")=="release").map(|v| MinecraftRelease{id:text(v,"id"),release_time:text(v,"releaseTime")}).collect())
}

#[tauri::command]
pub(crate) async fn get_loader_versions(minecraft_version: String, loader: String) -> Result<Vec<LoaderRelease>, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    let versions: Vec<LoaderRelease> = match loader.as_str() {
        "fabric" | "quilt" => {
            let base = if loader == "fabric" { "https://meta.fabricmc.net/v2/versions/loader/" } else { "https://meta.quiltmc.org/v3/versions/loader/" };
            let value: Value = client.get(format!("{base}{minecraft_version}")).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            value.as_array().into_iter().flatten().filter_map(|v| {
                let ver = v.get("loader").map(|l| text(l, "version")).unwrap_or_default();
                (!ver.is_empty()).then_some(LoaderRelease { version: ver, recommended: false })
            }).take(40).collect()
        }
        "forge" => {
            let value: Value = client.get("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            let promos = value.get("promos").unwrap_or(&Value::Null);
            let recommended = text(promos, &format!("{minecraft_version}-recommended"));
            let latest = text(promos, &format!("{minecraft_version}-latest"));
            let mut values = Vec::new();
            for ver in [recommended.as_str(), latest.as_str()] { if !ver.is_empty() && !values.iter().any(|v: &LoaderRelease| v.version == ver) { values.push(LoaderRelease { version: ver.into(), recommended: ver == recommended }); } }
            values
        }
        "neoforge" => {
            let minor = minecraft_version.split('.').skip(1).take(2).collect::<Vec<_>>().join(".");
            let xml = client.get("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.text().await.map_err(|e| e.to_string())?;
            let mut found: Vec<String> = xml.split("<version>").skip(1).filter_map(|s| s.split("</version>").next()).filter(|v| v.starts_with(&format!("{minor}."))).map(str::to_string).collect();
            found.sort(); found.reverse(); found.dedup(); found.truncate(40);
            found.into_iter().enumerate().map(|(i, version)| LoaderRelease { version, recommended: i == 0 }).collect()
        }
        _ => return Err("Unbekannter Modloader.".into()),
    };
    if versions.is_empty() { return Err("Für diese Minecraft-Version wurden keine Loader-Versionen gefunden.".into()); }
    Ok(versions)
}

#[tauri::command]
pub(crate) async fn get_pack_versions(pack: Pack, curseforge_key: String) -> Result<Vec<PackRelease>, String> {
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e| e.to_string())?;
    if pack.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", pack.id)).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let mut releases=data.as_array().into_iter().flatten().filter(|v| v.get("files").and_then(Value::as_array).map(|fs| fs.iter().any(|f| text(f,"filename").to_lowercase().ends_with(".mrpack"))).unwrap_or(false)).map(|v| {
            let deps=v.get("dependencies").unwrap_or(&Value::Null);
            let loader=["fabric-loader","forge","neoforge","quilt-loader"].iter().find_map(|k| { let x=text(deps,k); (!x.is_empty()).then_some(format!("{k} {x}")) }).unwrap_or_default();
            PackRelease { id:text(v,"id"), label:if text(v,"name").is_empty(){text(v,"version_number")}else{text(v,"name")}, game_version:v.get("game_versions").and_then(Value::as_array).and_then(|a|a.first()).and_then(Value::as_str).unwrap_or_default().into(), loader, loader_version:String::new(), released_at:text(v,"date_published") }
        }).collect::<Vec<_>>();
        releases.sort_by(|a,b| b.released_at.cmp(&a.released_at));
        return Ok(releases);
    }
    if curseforge_key.trim().is_empty() { return Err("Verbinde CurseForge, um Pack-Versionen zu laden.".into()); }
    let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50",pack.id)).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    let mut releases=data.get("data").and_then(Value::as_array).into_iter().flatten().filter(|f|text(f,"fileName").to_lowercase().ends_with(".zip")).map(|f| {
        let id=f.get("id").map(Value::to_string).unwrap_or_default();
        let idx=f.get("sortableGameVersion").and_then(Value::as_array).and_then(|a|a.first()).unwrap_or(&Value::Null);
        let game=f.get("gameVersions").and_then(Value::as_array).and_then(|a|a.iter().find_map(Value::as_str).map(str::to_string)).unwrap_or_default();
        let loader=idx.get("gameVersion").and_then(Value::as_str).unwrap_or("").to_string();
        PackRelease { id, label:if text(f,"displayName").is_empty(){text(f,"fileName")}else{text(f,"displayName")}, game_version:game, loader, loader_version:String::new(), released_at:text(f,"fileDate") }
    }).collect::<Vec<_>>();
    releases.sort_by(|a,b| b.released_at.cmp(&a.released_at));
    Ok(releases)
}

#[tauri::command]
pub(crate) async fn get_project_icon(source:String,project_id:String,curseforge_key:String)->Result<String,String>{
    let client=reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e|e.to_string())?;
    let data:Value=if source=="Modrinth"{
        client.get(format!("https://api.modrinth.com/v2/project/{project_id}")).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    }else{
        if curseforge_key.trim().is_empty(){return Err("Für CurseForge-Icons wird ein API-Key benötigt.".into());}
        client.get(format!("https://api.curseforge.com/v1/mods/{project_id}")).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    };
    let icon=if source=="Modrinth"{text(&data,"icon_url")}else{text(data.get("data").unwrap_or(&Value::Null).get("logo").unwrap_or(&Value::Null),"url")};
    if icon.is_empty(){Err("Für diesen Eintrag gibt es kein Icon.".into())}else{Ok(icon)}
}

/// Lädt das Icon eines installierten Modpacks nach (für Instanzen ohne Icon).
#[tauri::command]
pub(crate) async fn fetch_pack_icon(app: tauri::AppHandle, instance_id: String, curseforge_key: String) -> Result<Option<InstanceInfo>, String> {
    let base = instance_path(&app, &instance_id)?;
    let manifest = base.join("modhaven-instance.json");
    let mut info: InstanceInfo = serde_json::from_slice(&fs::read(&manifest).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    if !info.icon.is_empty() || info.project_id.is_empty() { return Ok(None); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (pack icon)").timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())?;
    let url = if info.source == "Modrinth" {
        let v: Value = client.get(format!("https://api.modrinth.com/v2/project/{}", info.project_id)).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        text(&v, "icon_url")
    } else if info.source == "CurseForge" && !curseforge_key.trim().is_empty() {
        let v: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}", info.project_id)).header("x-api-key", curseforge_key.trim()).send().await.map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        text(v.get("data").and_then(|d| d.get("logo")).unwrap_or(&Value::Null), "thumbnailUrl")
    } else { return Ok(None); };
    if !url.starts_with("https://") { return Ok(None); }
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if !response.status().is_success() { return Ok(None); }
    let content_type = response.headers().get(reqwest::header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or("").to_ascii_lowercase();
    let lower = url.to_ascii_lowercase();
    let ext = if content_type.contains("jpeg") || content_type.contains("jpg") || lower.ends_with(".jpg") || lower.ends_with(".jpeg") { "jpg" } else if content_type.contains("webp") || lower.ends_with(".webp") { "webp" } else { "png" };
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    if bytes.is_empty() || bytes.len() > 2 * 1024 * 1024 { return Ok(None); }
    store_instance_icon(&base, &mut info, &bytes, ext);
    fs::write(&manifest, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    Ok(Some(info))
}
