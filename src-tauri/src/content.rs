//! Mods, Ressourcenpakete und Shader einzeln installieren.

use crate::*;

pub(crate) async fn content_versions(client: &reqwest::Client, project: &Pack, version: &str, loader: &str, key: &str, kind: &str) -> Result<Vec<ContentRelease>,String> {
    let extension=if kind=="mod"{".jar"}else{".zip"};
    if project.source=="Modrinth" {
        let mut params=Vec::<(String,String)>::new();
        if !version.is_empty(){params.push(("game_versions".into(),serde_json::json!([version]).to_string()));}
        if kind=="mod"&&!loader.is_empty(){params.push(("loaders".into(),serde_json::json!([loader]).to_string()));}
        let data:Value=client.get(format!("https://api.modrinth.com/v2/project/{}/version",project.id)).query(&params).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
        return Ok(data.as_array().into_iter().flatten().filter_map(|v|{
            let files=v.get("files")?.as_array()?;
            let file=files.iter().find(|f|text(f,"filename").to_lowercase().ends_with(extension)&&f.get("primary").and_then(Value::as_bool)==Some(true)).or_else(||files.iter().find(|f|text(f,"filename").to_lowercase().ends_with(extension)))?;
            Some(ContentRelease{id:text(v,"id"),label:if text(v,"version_number").is_empty(){text(v,"name")}else{text(v,"version_number")},file_name:text(file,"filename")})
        }).collect());
    }
    if key.trim().is_empty(){return Err("Verbinde CurseForge, um Versionen abzurufen.".into());}
    let mut req=client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50",project.id)).header("x-api-key",key);
    if !version.is_empty(){req=req.query(&[("gameVersion",version)]);}
    let loader_id=match loader{"forge"=>Some("1"),"fabric"=>Some("4"),"quilt"=>Some("5"),"neoforge"=>Some("6"),_=>None};
    if kind=="mod" { if let Some(id)=loader_id {req=req.query(&[("modLoaderType",id)]);} }
    let data:Value=req.send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    Ok(data.get("data").and_then(Value::as_array).into_iter().flatten().filter(|f|text(f,"fileName").to_lowercase().ends_with(extension)).map(|f|ContentRelease{id:f.get("id").map(Value::to_string).unwrap_or_default(),label:if text(f,"displayName").is_empty(){text(f,"fileName")}else{text(f,"displayName")},file_name:text(f,"fileName")}).collect())
}

#[tauri::command]
pub(crate) async fn get_content_versions(project:Pack, version:String, loader:String, curseforge_key:String, kind:String)->Result<Vec<ContentRelease>,String>{
    if !["mod","resourcepack","shader"].contains(&kind.as_str()){return Err("Unbekannter Inhaltstyp.".into());}
    let client=reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"))).build().map_err(|e|e.to_string())?;
    content_versions(&client,&project,&version,&loader.to_lowercase(),&curseforge_key,&kind).await
}

pub(crate) async fn modrinth_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
    let mut params = Vec::<(String, String)>::new();
    if !version.is_empty() { params.push(("game_versions".into(), serde_json::json!([version]).to_string())); }
    if !loader.is_empty() { params.push(("loaders".into(), serde_json::json!([loader]).to_string())); }
    let endpoint=if version_id.is_empty(){format!("https://api.modrinth.com/v2/project/{id}/version")}else{format!("https://api.modrinth.com/v2/project/{id}/version/{version_id}")};
    let versions: Value = client.get(endpoint).query(&params).send().await
        .map_err(|e| format!("Modrinth-Versionen: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let single=versions.is_object();
    let records = if single { vec![&versions] } else { versions.as_array().ok_or("Modrinth hat keine kompatible Version zurückgegeben.")?.iter().collect() };
    for record in records {
        if let Some(files) = record.get("files").and_then(Value::as_array) {
            let extension = if kind == "mod" { ".jar" } else { ".zip" };
            let file = files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(extension) && f.get("primary").and_then(Value::as_bool) == Some(true))
                .or_else(|| files.iter().find(|f| text(f, "filename").to_lowercase().ends_with(extension)));
            if let Some(file) = file {
                let url = text(file, "url"); let name = text(file, "filename");
                if !url.is_empty() { return Ok((url, name, text(record,"id"))); }
            }
        }
    }
    Err("Für diese Version und diesen Loader wurde keine Mod-JAR gefunden.".into())
}

pub(crate) async fn curseforge_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, key: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
    if key.trim().is_empty() { return Err("Zum Hinzufügen von CurseForge-Mods zuerst einen API-Key verbinden.".into()); }
    let mut request = client.get(format!("https://api.curseforge.com/v1/mods/{id}/files?pageSize=50")).header("x-api-key", key);
    if !version.is_empty() { request = request.query(&[("gameVersion", version)]); }
    let loader_id = match loader { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
    if let Some(loader_id) = loader_id { request = request.query(&[("modLoaderType", loader_id)]); }
    let response: Value = request.send().await.map_err(|e| format!("CurseForge-Dateien: {e}"))?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    let files = response.get("data").and_then(Value::as_array).ok_or("CurseForge hat keine Mod-Dateien zurückgegeben.")?;
    for file in files.iter().filter(|f|version_id.is_empty()||f.get("id").map(Value::to_string).as_deref()==Some(version_id)) {
        let name = text(file, "fileName");
        if !name.to_lowercase().ends_with(if kind == "mod" { ".jar" } else { ".zip" }) { continue; }
        check_curseforge_file_available(file, "diese CurseForge-Datei")?;
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let response = client.get(format!("https://api.curseforge.com/v1/mods/{id}/files/{file_id}/download-url")).header("x-api-key", key).send().await.map_err(|e| e.to_string())?;
            if !response.status().is_success() { return Err(curseforge_download_error(response.status(), "diese CurseForge-Datei")); }
            let result: Value = response.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok((url, name, file.get("id").map(Value::to_string).unwrap_or_default())); }
    }
    Err("CurseForge stellt für diese Version keinen Download-Link bereit. Die Datei kann entfernt oder für Drittanbieter-Launcher gesperrt sein; Modhaven umgeht solche Sperren nicht.".into())
}

pub(crate) const SUGGESTED_MODS: &[&str] = &["fabric-api", "sodium", "lithium", "iris", "modmenu", "ferrite-core", "modernfix", "immediatelyfast", "entityculling", "embeddium", "jei", "emi", "mouse-tweaks", "appleskin", "jade", "xaeros-minimap", "xaeros-world-map"];

pub(crate) fn modrinth_project_pack(project: &Value, version: &str, loader: &str) -> Pack {
    let slug = text(project, "slug");
    Pack {
        source: "Modrinth".into(),
        id: text(project, "id"),
        slug: slug.clone(),
        title: text(project, "title"),
        description: text(project, "description"),
        icon: text(project, "icon_url"),
        url: format!("https://modrinth.com/mod/{slug}"),
        downloads: number(project, "downloads"),
        version: version.into(),
        loader: loader.into(),
        score: number(project, "followers"),
    }
}

pub(crate) fn curseforge_mod_pack(item: &Value) -> Pack {
    let logo = item.get("logo").unwrap_or(&Value::Null);
    let slug = text(item, "slug");
    let site = item.get("links").map(|l| text(l, "websiteUrl")).unwrap_or_default();
    Pack {
        source: "CurseForge".into(),
        id: item.get("id").map(Value::to_string).unwrap_or_default(),
        slug: slug.clone(),
        title: text(item, "name"),
        description: text(item, "summary"),
        icon: text(logo, "url"),
        url: if site.is_empty() { format!("https://www.curseforge.com/minecraft/mc-mods/{slug}") } else { site },
        downloads: number(item, "downloadCount"),
        version: String::new(),
        loader: String::new(),
        score: number(item, "downloadCount"),
    }
}

/// Bekannte, nützliche Mods, die zu Minecraft-Version und Loader der Instanz passen.
#[tauri::command]
pub(crate) async fn suggest_mods(version: String, loader: String) -> Result<Vec<Pack>, String> {
    let loader = loader.to_lowercase();
    if !matches!(loader.as_str(), "fabric" | "quilt" | "forge" | "neoforge") { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (suggestions)").timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let ids = serde_json::json!(SUGGESTED_MODS).to_string();
    let projects: Value = client.get("https://api.modrinth.com/v2/projects").query(&[("ids", ids)]).send().await
        .map_err(|e| format!("Modrinth: {e}"))?.error_for_status().map_err(|e| format!("Modrinth: {e}"))?.json().await.map_err(|e| e.to_string())?;
    let projects: Vec<Value> = projects.as_array().cloned().unwrap_or_default();
    let checks = projects.iter().map(|project| {
        let client = client.clone();
        let id = text(project, "id");
        let params = vec![("game_versions", serde_json::json!([version]).to_string()), ("loaders", serde_json::json!([loader]).to_string())];
        async move {
            match client.get(format!("https://api.modrinth.com/v2/project/{id}/version")).query(&params).send().await {
                Ok(response) if response.status().is_success() => response.json::<Value>().await.ok().and_then(|v| v.as_array().map(|a| !a.is_empty())).unwrap_or(false),
                _ => false,
            }
        }
    }).collect::<Vec<_>>();
    let fits = futures_util::future::join_all(checks).await;
    let mut result: Vec<(usize, Pack)> = projects.iter().zip(fits).filter(|(_, ok)| *ok)
        .map(|(project, _)| (SUGGESTED_MODS.iter().position(|slug| *slug == text(project, "slug")).unwrap_or(usize::MAX), modrinth_project_pack(project, &version, &loader)))
        .collect();
    result.sort_by_key(|(index, _)| *index);
    Ok(result.into_iter().map(|(_, pack)| pack).collect())
}

/// Pflicht-Abhängigkeiten der Mod-Version, die für diese Instanz installiert würde.
#[tauri::command]
pub(crate) async fn get_required_dependencies(source: String, project_id: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (dependencies)").timeout(std::time::Duration::from_secs(20)).build().map_err(|e| e.to_string())?;
    let loader = loader.to_lowercase();
    let mut result = Vec::<Pack>::new();
    if source == "Modrinth" {
        let mut params = Vec::<(String, String)>::new();
        if !version.is_empty() { params.push(("game_versions".into(), serde_json::json!([version]).to_string())); }
        if !loader.is_empty() { params.push(("loaders".into(), serde_json::json!([loader]).to_string())); }
        let versions: Value = client.get(format!("https://api.modrinth.com/v2/project/{project_id}/version")).query(&params).send().await
            .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let record = versions.as_array().and_then(|list| list.iter().find(|r| r.get("files").and_then(Value::as_array).map(|files| files.iter().any(|f| text(f, "filename").to_lowercase().ends_with(".jar"))).unwrap_or(false)));
        let Some(record) = record else { return Ok(result); };
        let mut seen = HashSet::<String>::new();
        for dependency in record.get("dependencies").and_then(Value::as_array).into_iter().flatten() {
            if text(dependency, "dependency_type") != "required" { continue; }
            let id = text(dependency, "project_id");
            if id.is_empty() || id == project_id || !seen.insert(id.clone()) { continue; }
            let Ok(response) = client.get(format!("https://api.modrinth.com/v2/project/{id}")).send().await else { continue; };
            if !response.status().is_success() { continue; }
            if let Ok(project) = response.json::<Value>().await { result.push(modrinth_project_pack(&project, &version, &loader)); }
        }
    } else if source == "CurseForge" {
        if curseforge_key.trim().is_empty() { return Ok(result); }
        let mut request = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files?pageSize=50")).header("x-api-key", curseforge_key.trim());
        if !version.is_empty() { request = request.query(&[("gameVersion", version.as_str())]); }
        let loader_id = match loader.as_str() { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
        if let Some(loader_id) = loader_id { request = request.query(&[("modLoaderType", loader_id)]); }
        let response: Value = request.send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let file = response.get("data").and_then(Value::as_array).and_then(|files| files.iter().find(|f| text(f, "fileName").to_lowercase().ends_with(".jar")));
        let Some(file) = file else { return Ok(result); };
        let mut seen = HashSet::<String>::new();
        for dependency in file.get("dependencies").and_then(Value::as_array).into_iter().flatten() {
            if dependency.get("relationType").and_then(Value::as_u64) != Some(3) { continue; }
            let id = dependency.get("modId").map(Value::to_string).unwrap_or_default();
            if id.is_empty() || id == project_id || !seen.insert(id.clone()) { continue; }
            let Ok(response) = client.get(format!("https://api.curseforge.com/v1/mods/{id}")).header("x-api-key", curseforge_key.trim()).send().await else { continue; };
            if !response.status().is_success() { continue; }
            if let Ok(body) = response.json::<Value>().await {
                if let Some(item) = body.get("data") { result.push(curseforge_mod_pack(item)); }
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ModCompat { pub(crate) game_version: String, pub(crate) loaders: Vec<String> }

pub(crate) fn release_version_key(version: &str) -> Option<Vec<u32>> {
    let parts: Vec<&str> = version.split('.').collect();
    if !(parts.len() == 2 || parts.len() == 3) { return None; }
    parts.iter().map(|p| p.parse::<u32>().ok()).collect()
}

/// Welche Minecraft-Versionen und Loader unterstützt eine Mod?
#[tauri::command]
pub(crate) async fn get_mod_compatibility(project: Pack, curseforge_key: String) -> Result<Vec<ModCompat>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.3 (compatibility)").timeout(std::time::Duration::from_secs(25)).build().map_err(|e| e.to_string())?;
    let mut table = BTreeMap::<String, std::collections::BTreeSet<String>>::new();
    let wanted = ["fabric", "quilt", "forge", "neoforge"];
    if project.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", project.id)).send().await
            .map_err(|e| format!("Modrinth: {e}"))?.error_for_status().map_err(|e| format!("Modrinth: {e}"))?.json().await.map_err(|e| e.to_string())?;
        for record in data.as_array().into_iter().flatten() {
            let has_jar = record.get("files").and_then(Value::as_array).map(|files| files.iter().any(|f| text(f, "filename").to_lowercase().ends_with(".jar"))).unwrap_or(false);
            if !has_jar { continue; }
            let loaders: Vec<String> = record.get("loaders").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).filter(|l| wanted.contains(l)).map(str::to_string).collect();
            if loaders.is_empty() { continue; }
            for game in record.get("game_versions").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                if release_version_key(game).is_none() { continue; }
                table.entry(game.to_string()).or_default().extend(loaders.iter().cloned());
            }
        }
    } else {
        if curseforge_key.trim().is_empty() { return Err("Verbinde CurseForge, um die Versionen dieser Mod abzurufen.".into()); }
        let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}", project.id)).header("x-api-key", curseforge_key.trim()).send().await
            .map_err(|e| format!("CurseForge: {e}"))?.error_for_status().map_err(|e| format!("CurseForge: {e}"))?.json().await.map_err(|e| e.to_string())?;
        for index in data.get("data").and_then(|d| d.get("latestFilesIndexes")).and_then(Value::as_array).into_iter().flatten() {
            let game = text(index, "gameVersion");
            if release_version_key(&game).is_none() { continue; }
            let loader = match index.get("modLoader").and_then(Value::as_u64) { Some(1) => "forge", Some(4) => "fabric", Some(5) => "quilt", Some(6) => "neoforge", _ => continue };
            table.entry(game).or_default().insert(loader.to_string());
        }
    }
    let mut result: Vec<ModCompat> = table.into_iter().map(|(game_version, loaders)| ModCompat { game_version, loaders: loaders.into_iter().collect() }).collect();
    result.sort_by(|a, b| release_version_key(&b.game_version).cmp(&release_version_key(&a.game_version)));
    if result.is_empty() { return Err("Für diese Mod wurden keine unterstützten Versionen gefunden.".into()); }
    Ok(result)
}

#[tauri::command]
pub(crate) async fn install_mod(app: tauri::AppHandle, instance_id: String, mod_project: Pack, version: String, loader: String, curseforge_key: String, kind: String, file_version_id: String, version_label: String, replace_file: String) -> Result<InstalledMod, String> {
    if instance_id.trim().is_empty() { return Err("Ungültige Instanz.".into()); }
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let instance_root = &base;
    if !instance_root.is_dir() { return Err("Instanzordner wurde nicht gefunden. Öffne die Instanz erneut.".into()); }
    fs::create_dir_all(&root).map_err(|e| format!("Zielordner konnte nicht erstellt werden: {e}"))?;
    let client = reqwest::Client::builder().user_agent(concat!("Modhaven/", env!("CARGO_PKG_VERSION"), " (mod manager)")).build().map_err(|e| e.to_string())?;
    let (url, original_name, resolved_version_id) = if mod_project.source == "Modrinth" {
        modrinth_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &kind, &file_version_id).await?
    } else {
        curseforge_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &curseforge_key, &kind, &file_version_id).await?
    };
    let response = client.get(&url).send().await.map_err(|e| format!("Mod-Download: {e}"))?;
    if mod_project.source == "CurseForge" && !response.status().is_success() { return Err(curseforge_download_error(response.status(), "diese Mod")); }
    let response = response.error_for_status().map_err(|e| e.to_string())?;
    let bytes = response.bytes().await.map_err(|e| e.to_string())?;
    let extension = if kind == "mod" { ".jar" } else { ".zip" };
    let leaf = Path::new(&original_name).file_name().and_then(|s| s.to_str()).unwrap_or("content.zip");
    let mut file_name = leaf.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')') { c } else { '_' }).collect::<String>();
    if !file_name.to_lowercase().ends_with(extension) { file_name.push_str(extension); }
    let path = root.join(&file_name);
    let old_name=replace_file.chars().map(|c|if c.is_ascii_alphanumeric()||matches!(c,'.'|'-'|'_'|'('|')'){c}else{'_'}).collect::<String>();
    let old_path=if old_name.is_empty(){None}else{Some(root.join(&old_name))};
    if let Some(old)=&old_path { if !old.is_file(){return Err("Die bisherige Datei wurde nicht gefunden.".into());} }
    if path.exists() && old_path.as_ref()!=Some(&path) { return Err("Eine Datei mit diesem Namen liegt bereits in der Instanz.".into()); }
    let stamp=SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e|e.to_string())?.as_nanos();
    let temp=root.join(format!(".modhaven-{stamp}.tmp"));
    let backup=root.join(format!(".modhaven-{stamp}.bak"));
    fs::write(&temp,bytes).map_err(|e|format!("Datei konnte nicht gespeichert werden: {e}"))?;
    if let Some(old)=&old_path { if let Err(e)=fs::rename(old,&backup){let _=fs::remove_file(&temp);return Err(e.to_string());} }
    if let Err(e)=fs::rename(&temp,&path){if old_path.is_some(){let _=fs::rename(&backup,old_path.as_ref().unwrap());}let _=fs::remove_file(&temp);return Err(e.to_string());}
    let installed = InstalledMod { kind:kind.clone(), source: mod_project.source, id: mod_project.id, title: mod_project.title, file_name:file_name.clone(), url: mod_project.url, version_id:resolved_version_id, version_label:if version_label.trim().is_empty(){"Aktuelle Version".into()}else{version_label}, icon:mod_project.icon, enabled:true };
    {
        let manifest_path = base.join("modhaven-instance.json");
        if manifest_path.exists() {
            let update = (|| -> Result<(), String> {
                let data = fs::read(&manifest_path).map_err(|e| e.to_string())?;
                let mut info: InstanceInfo = serde_json::from_slice(&data).map_err(|e| e.to_string())?;
                info.mods.retain(|item|!(item.file_name==old_name && item.kind==kind));
                info.mods.push(installed.clone());
                fs::write(&manifest_path, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            })();
            if let Err(error) = update { let _ = fs::remove_file(&path); if old_path.is_some(){let _=fs::rename(&backup,old_path.as_ref().unwrap());} return Err(error); }
        }
    }
    if old_path.is_some(){let _=fs::remove_file(backup);}
    Ok(installed)
}
