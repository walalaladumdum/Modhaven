use futures_util::{join, stream, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{fs, io::Cursor, path::{Path, PathBuf}, process::Command, time::{SystemTime, UNIX_EPOCH}};
use tauri::Manager;
use mc_launcher_core::{account::Account, auth::microsoft_account as msa, launcher::Launcher, install::InstallRequest, loader::{common::{LoaderSpec, LoaderVersion}}, command::builder::LaunchOptions};

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct AuthProfile { id: String, name: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AuthStatus { client_id: String, profile: Option<AuthProfile>, connected: bool }

#[derive(Deserialize)]
struct DeviceCodeResponse { device_code: String, user_code: String, verification_uri: String, message: String, interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceLoginStart { device_code: String, user_code: String, verification_uri: String, message: String, interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceLoginPoll { status: String, profile: Option<AuthProfile> }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Pack {
    source: String,
    id: String,
    slug: String,
    title: String,
    description: String,
    icon: String,
    url: String,
    downloads: u64,
    version: String,
    loader: String,
    score: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstalledMod {
    #[serde(default = "default_content_kind")]
    kind: String,
    source: String,
    id: String,
    title: String,
    file_name: String,
    url: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    version_label: String,
    #[serde(default)]
    icon: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstanceInfo {
    id: String,
    name: String,
    version: String,
    loader: String,
    #[serde(default)]
    loader_version: String,
    source: String,
    path: String,
    mods: Vec<InstalledMod>,
    #[serde(default)]
    icon: String,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct PackRelease {
    id: String,
    label: String,
    game_version: String,
    loader: String,
    loader_version: String,
    released_at: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct LoaderRelease {
    version: String,
    recommended: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct MinecraftRelease { id: String, release_time: String }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ContentRelease { id: String, label: String, file_name: String }

fn default_content_kind() -> String { "mod".into() }

fn auth_entry() -> Result<keyring::Entry, String> { keyring::Entry::new("Modhaven", "microsoft-refresh-token").map_err(|e| e.to_string()) }
fn auth_profile_path(app: &tauri::AppHandle) -> Result<PathBuf, String> { Ok(app.path().app_data_dir().map_err(|e| e.to_string())?.join("microsoft-profile.json")) }

#[tauri::command]
fn get_auth_status(app: tauri::AppHandle) -> Result<AuthStatus, String> {
    let dir=app.path().app_data_dir().map_err(|e|e.to_string())?; fs::create_dir_all(&dir).map_err(|e|e.to_string())?;
    let client_id=fs::read_to_string(dir.join("microsoft-client-id.txt")).unwrap_or_default();
    let profile=fs::read(auth_profile_path(&app)?).ok().and_then(|data|serde_json::from_slice(&data).ok());
    let connected=auth_entry().ok().and_then(|entry|entry.get_password().ok()).is_some();
    Ok(AuthStatus{client_id,profile,connected})
}

#[tauri::command]
async fn save_microsoft_client_id(app: tauri::AppHandle, client_id: String) -> Result<(), String> {
    let value=client_id.trim(); if value.len()<20 || !value.contains('-') { return Err("Die App-ID sieht ungültig aus. Bitte kopiere die Anwendungs-ID aus der App-Registrierung.".into()); }
    let path=app.path().app_data_dir().map_err(|e|e.to_string())?; fs::create_dir_all(&path).map_err(|e|e.to_string())?;
    fs::write(path.join("microsoft-client-id.txt"),value).map_err(|e|e.to_string())
}

#[tauri::command]
async fn start_microsoft_login(app: tauri::AppHandle) -> Result<DeviceLoginStart, String> {
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Bitte richte zuerst deine Microsoft-App-ID ein.".into());}
    let response=reqwest::Client::new().post("https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode")
        .form(&[("client_id",client_id.trim()),("scope","XboxLive.signin offline_access")]).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?;
    let data:DeviceCodeResponse=response.json().await.map_err(|e|e.to_string())?;
    Ok(DeviceLoginStart{device_code:data.device_code,user_code:data.user_code,verification_uri:data.verification_uri,message:data.message,interval:data.interval.max(3)})
}

#[tauri::command]
async fn poll_microsoft_login(app: tauri::AppHandle, device_code: String) -> Result<DeviceLoginPoll, String> {
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Die Microsoft-App-ID fehlt.".into());}
    let client=reqwest::Client::new();
    let response=client.post("https://login.microsoftonline.com/consumers/oauth2/v2.0/token").form(&[("grant_type","urn:ietf:params:oauth:grant-type:device_code"),("client_id",client_id.trim()),("device_code",device_code.as_str())]).send().await.map_err(|e|e.to_string())?;
    let status=response.status(); let token:Value=response.json().await.map_err(|e|e.to_string())?;
    if !status.is_success() { let error=text(&token,"error"); if error=="authorization_pending"||error=="slow_down" {return Ok(DeviceLoginPoll{status:"pending".into(),profile:None});} if error=="authorization_declined"||error=="expired_token" {return Err("Die Anmeldung wurde abgebrochen oder der Code ist abgelaufen. Bitte starte sie erneut.".into());} return Err(format!("Microsoft-Anmeldung fehlgeschlagen: {}",text(&token,"error_description"))); }
    let oauth_access=text(&token,"access_token"); let refresh=text(&token,"refresh_token");
    let xbl=msa::authenticate_with_xbl(&oauth_access).map_err(|e|format!("Xbox-Anmeldung fehlgeschlagen: {e}"))?;
    let userhash=xbl.display_claims.xui.first().ok_or("Microsoft hat kein Xbox-Profil zurückgegeben.")?.uhs.clone();
    let xsts=msa::authenticate_with_xsts(&xbl.token).map_err(|e|format!("Xbox-Anmeldung fehlgeschlagen: {e}"))?;
    let minecraft=msa::authenticate_with_minecraft(&userhash,&xsts.token).map_err(|e|format!("Minecraft-Anmeldung fehlgeschlagen: {e}"))?;
    let profile=msa::get_profile(&minecraft.access_token).map_err(|e|format!("Minecraft-Profil konnte nicht geladen werden: {e}"))?;
    let p=AuthProfile{id:profile.id,name:profile.name};
    auth_entry()?.set_password(&refresh).map_err(|e|format!("Anmeldedaten konnten nicht im System-Schlüsselspeicher gespeichert werden: {e}"))?;
    fs::write(auth_profile_path(&app)?,serde_json::to_vec(&p).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(DeviceLoginPoll{status:"complete".into(),profile:Some(p)})
}

#[tauri::command]
fn sign_out_microsoft(app: tauri::AppHandle) -> Result<(), String> {
    match auth_entry()?.delete_credential(){Ok(())|Err(keyring::Error::NoEntry)=>{},Err(e)=>return Err(e.to_string())}
    let path=auth_profile_path(&app)?; if path.exists(){fs::remove_file(path).map_err(|e|e.to_string())?;} Ok(())
}

#[tauri::command]
async fn test_microsoft_login(app: tauri::AppHandle) -> Result<AuthProfile, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let client_id=get_auth_status(app.clone())?.client_id;
        if client_id.trim().is_empty(){return Err("Die Microsoft-App-ID fehlt. Bitte richte sie erneut ein.".into());}
        let refresh=auth_entry()?.get_password().map_err(|_|"Kein Microsoft-Konto verbunden. Bitte melde dich erneut an.".to_string())?;
        let result=msa::complete_refresh(client_id.trim(),None,&refresh).map_err(|e|format!("Verbindungstest fehlgeschlagen: {e}"))?;
        if !result.refresh_token.is_empty(){auth_entry()?.set_password(&result.refresh_token).map_err(|e|format!("Microsoft-Token konnte nicht im Windows-Schlüsselspeicher erneuert werden: {e}"))?;}
        let profile=AuthProfile{id:result.id,name:result.name};
        fs::write(auth_profile_path(&app)?,serde_json::to_vec(&profile).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
        Ok(profile)
    }).await.map_err(|e|e.to_string())?
}

fn required_java(version:&str)->u32 {
    let parts=version.split('.').filter_map(|v|v.parse::<u32>().ok()).collect::<Vec<_>>();
    let minor=parts.get(1).copied().unwrap_or(0); let patch=parts.get(2).copied().unwrap_or(0);
    if parts.first().copied().unwrap_or(1)>=26 {25} else if minor>=21 || (minor==20 && patch>=5) {21} else if minor>=18 {17} else if minor==17 {16} else {8}
}

fn find_compatible_java(major:u32)->Result<PathBuf,String>{
    let candidates:Vec<PathBuf>=if cfg!(windows){Command::new("where.exe").arg("java.exe").output().ok().filter(|o|o.status.success()).map(|o|String::from_utf8_lossy(&o.stdout).lines().map(PathBuf::from).collect()).unwrap_or_default()}else{vec![PathBuf::from("java")]};
    for executable in candidates { let output=Command::new(&executable).arg("-version").output(); if let Ok(out)=output { let text=format!("{}{}",String::from_utf8_lossy(&out.stdout),String::from_utf8_lossy(&out.stderr)); let marker=text.split("version ").nth(1).unwrap_or("").trim_matches(['"',' ']); let found=if marker.starts_with("1."){marker.split('.').nth(1).and_then(|x|x.parse().ok()).unwrap_or(0)}else{marker.split('.').next().and_then(|x|x.parse().ok()).unwrap_or(0)}; if found>=major{return Ok(executable);} } }
    Err(format!("Für Minecraft {major} ist Java {major} oder neuer erforderlich. Modhaven hat keine passende systemweite Java-Installation gefunden. Bitte installiere Java {major} und starte Modhaven neu."))
}

#[tauri::command]
async fn launch_instance(app: tauri::AppHandle, instance_id: String) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || launch_instance_blocking(app,&instance_id)).await.map_err(|e|e.to_string())?
}

fn launch_instance_blocking(app:tauri::AppHandle,id:&str)->Result<(),String>{
    let base=instance_path(&app,id)?; let data=fs::read(base.join("modhaven-instance.json")).map_err(|e|e.to_string())?; let info:InstanceInfo=serde_json::from_slice(&data).map_err(|e|e.to_string())?;
    let client_id=get_auth_status(app.clone())?.client_id; if client_id.trim().is_empty(){return Err("Bitte richte zuerst deine Microsoft-App-ID ein.".into());}
    let refresh=auth_entry()?.get_password().map_err(|_|"Melde dich zuerst mit deinem Microsoft-Konto an.".to_string())?;
    let account_data=msa::complete_refresh(client_id.trim(),None,&refresh).map_err(|e|format!("Microsoft-Anmeldung ist abgelaufen. Bitte melde dich erneut an. ({e})"))?;
    if !account_data.refresh_token.is_empty(){auth_entry()?.set_password(&account_data.refresh_token).map_err(|e|format!("Microsoft-Token konnte nicht im Windows-Schlüsselspeicher erneuert werden: {e}"))?;}
    let account=Account::Microsoft{username:account_data.name,uuid:account_data.id,access_token:account_data.access_token};
    let mc_dir=base.join(".minecraft"); fs::create_dir_all(&mc_dir).map_err(|e|e.to_string())?;
    let launcher=Launcher::new(&mc_dir);
    launcher.install(InstallRequest::vanilla(&info.version)).map_err(|e|format!("Minecraft-Dateien konnten nicht vorbereitet werden: {e}"))?;
    let java_info=mc_launcher_core::runtime::get_version_runtime_information(&info.version,&mc_dir);
    let java_major=java_info.as_ref().map(|v|v.java_major_version as u32).unwrap_or_else(||required_java(&info.version));
    let java=match find_compatible_java(java_major){Ok(path)=>path,Err(_)=>{
        let runtime_name=java_info.map(|v|v.name).ok_or_else(||format!("Java {java_major} wird benötigt, aber Mojang hat keine passende Laufzeit für Minecraft {} bereitgestellt.",info.version))?;
        let runtime_root=PathBuf::from(get_storage_location(app.clone())?);
        let path=mc_launcher_core::runtime::get_executable_path(&runtime_name,&runtime_root);
        if path.as_ref().is_none_or(|p|!p.is_file()){
            mc_launcher_core::runtime::install_jvm_runtime(&runtime_name,&runtime_root,&mc_launcher_core::types::CallbackDict::default()).map_err(|e|format!("Java {java_major} wird benötigt. Die passende Java-Laufzeit konnte nicht heruntergeladen werden: {e}"))?;
        }
        mc_launcher_core::runtime::get_executable_path(&runtime_name,&runtime_root).ok_or_else(||format!("Die verwaltete Java-{java_major}-Laufzeit wurde installiert, aber ihre Startdatei fehlt."))?
    }};
    let loader=match info.loader.to_ascii_lowercase().as_str(){"fabric"=>Some(LoaderSpec::Fabric{version:if info.loader_version.is_empty(){LoaderVersion::LatestStable}else{LoaderVersion::Exact(info.loader_version.clone())}}),"quilt"=>Some(LoaderSpec::Quilt{version:if info.loader_version.is_empty(){LoaderVersion::LatestStable}else{LoaderVersion::Exact(info.loader_version.clone())}}),"forge"=>Some(LoaderSpec::Forge{version:if info.loader_version.is_empty(){LoaderVersion::Latest}else{LoaderVersion::Exact(info.loader_version.clone())}}),"neoforge"=>Some(LoaderSpec::NeoForge{version:if info.loader_version.is_empty(){LoaderVersion::Latest}else{LoaderVersion::Exact(info.loader_version.clone())}}),_=>None};
    let install=launcher.install(InstallRequest{minecraft_version:info.version.clone(),loader,java_executable:Some(java.clone()),java:mc_launcher_core::install::JavaInstallPolicy::Auto}).map_err(|e|format!("Minecraft konnte nicht vorbereitet werden: {e}"))?;
    let version=launcher.load_version(&install.version_id).map_err(|e|e.to_string())?;
    let command=launcher.build_launch_command_from_version(&version,LaunchOptions{account,java_executable:Some(java),game_directory:Some(mc_dir),launcher_name:"Modhaven".into(),launcher_version:"0.3".into(),..Default::default()}).map_err(|e|e.to_string())?;
    let mut child=Command::new(&command.executable).args(&command.args).current_dir(&command.working_dir).envs(command.env).spawn().map_err(|e|format!("Minecraft konnte nicht gestartet werden: {e}"))?;
    std::thread::spawn(move||{let _=child.wait();}); Ok(())
}

fn text(value: &Value, key: &str) -> String {
    value.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or_default()
}

async fn search_modrinth(query: &str, version: &str, loader: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    let client = reqwest::Client::builder()
        .user_agent("Modhaven/0.2 (modpack launcher)")
        .build()
        .map_err(|e| e.to_string())?;
    let mut facets = vec![vec![format!("project_type:{project_type}")]];
    if !version.is_empty() { facets.push(vec![format!("versions:{version}")]); }
    if !loader.is_empty() && project_type == "mod" { facets.push(vec![format!("categories:{loader}")]); }
    let facets = serde_json::to_string(&facets).map_err(|e| e.to_string())?;
    let mut request = client.get("https://api.modrinth.com/v2/search")
        .query(&[("limit", "40"), ("index", if query.is_empty() { "downloads" } else { "relevance" }), ("facets", &facets)]);
    if !query.is_empty() { request = request.query(&[("query", query)]); }
    let response: Value = request.send().await.map_err(|e| format!("Modrinth: {e}"))?
        .error_for_status().map_err(|e| format!("Modrinth: {e}"))?
        .json().await.map_err(|e| format!("Modrinth: {e}"))?;
    let packs: Vec<Pack> = response.get("hits").and_then(Value::as_array).into_iter().flatten().map(|hit| {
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
            score: number(hit, "follows"),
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
    Ok(details)
}

async fn search_curseforge(query: &str, version: &str, loader: &str, key: &str, class_id: &str, project_type: &str) -> Result<Vec<Pack>, String> {
    if key.trim().is_empty() { return Ok(Vec::new()); }
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
    let mut request = client.get("https://api.curseforge.com/v1/mods/search")
        .header("x-api-key", key)
        .query(&[("gameId", "432"), ("classId", class_id), ("pageSize", "40"), ("sortField", "2"), ("sortOrder", "desc")]);
    if !query.is_empty() { request = request.query(&[("searchFilter", query)]); }
    if !version.is_empty() { request = request.query(&[("gameVersion", version)]); }
    let loader_id = match loader { "forge" => Some("1"), "fabric" => Some("4"), "quilt" => Some("5"), "neoforge" => Some("6"), _ => None };
    if let Some(id) = loader_id { request = request.query(&[("modLoaderType", id)]); }
    let response: Value = request.send().await.map_err(|e| format!("CurseForge: {e}"))?
        .error_for_status().map_err(|e| format!("CurseForge: {e}"))?
        .json().await.map_err(|e| format!("CurseForge: {e}"))?;
    let packs = response.get("data").and_then(Value::as_array).into_iter().flatten().map(|hit| {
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

fn title_rank(title: &str, query: &str) -> Option<i32> {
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
async fn search_packs(query: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, "modpack"),
        search_curseforge(&query, &version, &loader, &curseforge_key, "4471", "modpacks")
    );
    let mut packs = Vec::new();
    if let Ok(items) = modrinth { packs.extend(items); }
    if let Ok(items) = curseforge { packs.extend(items); }
    if packs.is_empty() && !query.is_empty() { return Err("Die Suche lieferte keine Ergebnisse. Prüfe Verbindung und CurseForge-Key.".into()); }
    packs.retain(|p| title_rank(&p.title, &query).is_some());
    packs.sort_by(|a, b| {
        let ar = title_rank(&a.title, &query).unwrap_or_default();
        let br = title_rank(&b.title, &query).unwrap_or_default();
        br.cmp(&ar).then_with(|| b.downloads.cmp(&a.downloads))
    });
    Ok(packs)
}

#[tauri::command]
async fn search_mods(query: String, version: String, loader: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, &loader, "mod"),
        search_curseforge(&query, &version, &loader, &curseforge_key, "6", "mc-mods")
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
async fn search_assets(query: String, version: String, asset_type: String, curseforge_key: String) -> Result<Vec<Pack>, String> {
    let (project_type, class_id, route) = match asset_type.as_str() {
        "resourcepack" => ("resourcepack", "12", "texture-packs"),
        "shader" => ("shader", "6552", "shaders"),
        _ => return Err("Unbekannter Inhaltstyp.".into()),
    };
    let (modrinth, curseforge) = join!(
        search_modrinth(&query, &version, "", project_type),
        search_curseforge(&query, &version, "", &curseforge_key, class_id, route)
    );
    let mut results = Vec::new();
    if let Ok(items) = modrinth { results.extend(items); }
    if let Ok(items) = curseforge { results.extend(items); }
    results.retain(|item| title_rank(&item.title, &query).is_some());
    results.sort_by(|a, b| title_rank(&b.title, &query).unwrap_or_default().cmp(&title_rank(&a.title, &query).unwrap_or_default()).then_with(|| b.downloads.cmp(&a.downloads)));
    if results.is_empty() && !query.is_empty() { return Err("Keine passenden Einträge gefunden. Prüfe Verbindung und CurseForge-Key.".into()); }
    Ok(results)
}

fn safe_component(value: &str) -> String {
    let mut result = value.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c.to_ascii_lowercase() } else { '-' }).collect::<String>();
    while result.contains("--") { result = result.replace("--", "-"); }
    result.trim_matches('-').to_string()
}

fn instances_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let setting = app_data.join("storage-root.txt");
    let root = fs::read_to_string(&setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or(app_data);
    let path = root.join("instances");
    fs::create_dir_all(&path).map_err(|e| e.to_string())?;
    Ok(path)
}

fn instance_path(app:&tauri::AppHandle,id:&str)->Result<PathBuf,String>{
    let root=instances_root(app)?;
    for entry in fs::read_dir(&root).map_err(|e|e.to_string())?.flatten(){
        let path=entry.path();
        if let Ok(bytes)=fs::read(path.join("modhaven-instance.json")){
            if let Ok(info)=serde_json::from_slice::<InstanceInfo>(&bytes){if info.id==id{return Ok(path);}}
        }
    }
    Err("Die Instanz wurde nicht gefunden.".into())
}

fn validate_folder_name(name:&str)->Result<(),String>{
    if name.trim().is_empty()||name=="."||name==".."||name.ends_with(' ')||name.ends_with('.')||name.chars().any(|c|c.is_control()||matches!(c,'<'|'>'|':'|'"'|'/'|'\\'|'|'|'?'|'*')){
        return Err("Der Name enthält Zeichen, die in einem Ordnernamen nicht erlaubt sind.".into());
    }
    let stem=name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if matches!(stem.as_str(),"CON"|"PRN"|"AUX"|"NUL"|"COM1"|"COM2"|"COM3"|"COM4"|"COM5"|"COM6"|"COM7"|"COM8"|"COM9"|"LPT1"|"LPT2"|"LPT3"|"LPT4"|"LPT5"|"LPT6"|"LPT7"|"LPT8"|"LPT9"){
        return Err("Dieser Name ist für einen Ordner reserviert.".into());
    }
    Ok(())
}

#[tauri::command]
fn get_storage_location(app: tauri::AppHandle) -> Result<String, String> {
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let setting = app_data.join("storage-root.txt");
    let root = fs::read_to_string(setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| app_data.to_string_lossy().to_string());
    Ok(root)
}

#[tauri::command]
fn set_storage_location(app: tauri::AppHandle, location: String) -> Result<Vec<InstanceInfo>, String> {
    let app_data = app.path().app_data_dir().map_err(|e| e.to_string())?;
    let setting = app_data.join("storage-root.txt");
    let current_root = fs::read_to_string(&setting).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).map(PathBuf::from).unwrap_or_else(|| app_data.clone());
    let target_root = PathBuf::from(location.trim());
    if location.trim().is_empty() { return Err("Bitte gib einen Zielordner an.".into()); }
    fs::create_dir_all(&target_root).map_err(|e| format!("Zielordner kann nicht angelegt werden: {e}"))?;
    let target_root = fs::canonicalize(&target_root).map_err(|e| e.to_string())?;
    let current_root = fs::canonicalize(&current_root).unwrap_or(current_root);
    if target_root == current_root {
        return fs::read_dir(current_root.join("instances")).map(|entries| entries.flatten().filter_map(|entry| fs::read(entry.path().join("modhaven-instance.json")).ok()).filter_map(|data| serde_json::from_slice::<InstanceInfo>(&data).ok()).collect()).map_err(|e| e.to_string());
    }
    let source = current_root.join("instances");
    let destination = target_root.join("instances");
    if target_root.starts_with(&source) || source.starts_with(&destination) {
        return Err("Der neue Speicherort darf nicht innerhalb des bisherigen Instanzordners liegen.".into());
    }
    if destination.exists() && fs::read_dir(&destination).map_err(|e| e.to_string())?.next().is_some() {
        return Err("Im Zielordner gibt es bereits einen Modhaven-Instanzordner mit Daten. Bitte wähle einen anderen Ordner.".into());
    }
    if source.exists() {
        fs::create_dir_all(&destination).map_err(|e| e.to_string())?;
        copy_folder_contents(&source, &destination).map_err(|e| format!("Daten konnten nicht vollständig kopiert werden: {e}"))?;
    }
    let mut instances = Vec::new();
    if destination.exists() {
        for entry in fs::read_dir(&destination).map_err(|e| e.to_string())?.flatten() {
            let metadata = entry.path().join("modhaven-instance.json");
            if let Ok(data) = fs::read(&metadata) {
                if let Ok(mut info) = serde_json::from_slice::<InstanceInfo>(&data) {
                    info.path = entry.path().to_string_lossy().to_string();
                    fs::write(metadata, serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                    instances.push(info);
                }
            }
        }
    }
    fs::write(&setting, target_root.to_string_lossy().as_bytes()).map_err(|e| format!("Speicherort konnte nicht gespeichert werden: {e}"))?;
    if source.exists() { let _ = fs::remove_dir_all(&source); }
    Ok(instances)
}

#[tauri::command]
fn create_instance(app: tauri::AppHandle, name: String, version: String, loader: String, loader_version: String) -> Result<InstanceInfo, String> {
    let clean_name = name.trim();
    if clean_name.is_empty() { return Err("Bitte gib deiner Instanz einen Namen.".into()); }
    validate_folder_name(clean_name)?;
    let slug=safe_component(clean_name);
    if slug.is_empty(){return Err("Der Name enthält keine verwendbaren Zeichen.".into());}
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis();
    let id = format!("{slug}-{stamp}");
    let path = instances_root(&app)?.join(clean_name);
    if path.exists(){return Err("Es gibt bereits einen Instanzordner mit diesem Namen.".into());}
    let mods_path = path.join(".minecraft").join("mods");
    fs::create_dir_all(&mods_path).map_err(|e| format!("Instanzordner konnte nicht erstellt werden: {e}"))?;
    let info = InstanceInfo { id, name: clean_name.to_string(), version, loader, loader_version, source: "Eigenes Modpack".into(), path: path.to_string_lossy().to_string(), mods: Vec::new(), icon: String::new() };
    let json = serde_json::to_vec_pretty(&info).map_err(|e| e.to_string())?;
    fs::write(path.join("modhaven-instance.json"), json).map_err(|e| e.to_string())?;
    fs::write(path.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\n", info.version, info.loader)).map_err(|e| e.to_string())?;
    Ok(info)
}

#[tauri::command]
async fn get_minecraft_versions() -> Result<Vec<MinecraftRelease>, String> {
    let response: Value = reqwest::Client::new().get("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
    Ok(response.get("versions").and_then(Value::as_array).into_iter().flatten().filter(|v| text(v,"type")=="release").map(|v| MinecraftRelease{id:text(v,"id"),release_time:text(v,"releaseTime")}).collect())
}

#[tauri::command]
fn rename_instance(app: tauri::AppHandle, instance_id: String, name: String, rename_folder: bool) -> Result<InstanceInfo, String> {
    let name=name.trim(); if name.is_empty() { return Err("Der Instanzname darf nicht leer sein.".into()); }
    let mut base=instance_path(&app,&instance_id)?;
    let manifest=base.join("modhaven-instance.json");
    let mut info:InstanceInfo=serde_json::from_slice(&fs::read(&manifest).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    info.name=name.to_string();
    if rename_folder {
        validate_folder_name(name)?;
        let destination=base.parent().unwrap_or(Path::new("")).join(name);
        if destination!=base&&destination.exists(){return Err("Ein Ordner mit diesem Namen ist bereits vorhanden.".into());}
        if destination!=base { fs::rename(&base,&destination).map_err(|e|format!("Instanzordner konnte nicht umbenannt werden: {e}"))?; base=destination; }
        info.path=base.to_string_lossy().to_string();
    }
    fs::write(base.join("modhaven-instance.json"),serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    fs::write(base.join("pack-info.txt"),format!("Name: {}\nMinecraft: {}\nLoader: {} {}\n",info.name,info.version,info.loader,info.loader_version)).map_err(|e|e.to_string())?;
    Ok(info)
}

fn encode_base64(bytes: &[u8]) -> String {
    const TABLE:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out=String::with_capacity(bytes.len().div_ceil(3)*4);
    for chunk in bytes.chunks(3) {
        let a=chunk[0] as u32; let b=*chunk.get(1).unwrap_or(&0) as u32; let c=*chunk.get(2).unwrap_or(&0) as u32;
        let value=(a<<16)|(b<<8)|c;
        for i in 0..4 { out.push(if i>chunk.len() { '=' } else { TABLE[((value>>(18-6*i))&63) as usize] as char }); }
    }
    out
}

#[tauri::command]
fn set_instance_icon(app: tauri::AppHandle, instance_id: String, image_path: String) -> Result<InstanceInfo,String> {
    let base=instance_path(&app,&instance_id)?;
    let source=PathBuf::from(image_path);
    let ext=source.extension().and_then(|s|s.to_str()).unwrap_or("").to_lowercase();
    let mime=match ext.as_str(){"png"=>"image/png","jpg"|"jpeg"=>"image/jpeg","webp"=>"image/webp","ico"=>"image/vnd.microsoft.icon",_=>return Err("Bitte wähle ein PNG-, JPG-, WEBP- oder ICO-Bild.".into())};
    let bytes=fs::read(&source).map_err(|e|format!("Bild konnte nicht gelesen werden: {e}"))?;
    if bytes.is_empty() || bytes.len()>2*1024*1024 { return Err("Das Icon muss kleiner als 2 MB sein.".into()); }
    let manifest=base.join("modhaven-instance.json");
    let mut info:InstanceInfo=serde_json::from_slice(&fs::read(&manifest).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    for entry in fs::read_dir(&base).map_err(|e|e.to_string())?.flatten() {
        let path=entry.path();
        if entry.file_name().to_string_lossy().starts_with("instance-icon.") { let _=fs::remove_file(path); }
    }
    let icon_file=base.join(format!("instance-icon.{ext}"));
    fs::write(&icon_file,&bytes).map_err(|e|e.to_string())?;
    info.icon=format!("data:{mime};base64,{}",encode_base64(&bytes));
    fs::write(&manifest,serde_json::to_vec_pretty(&info).map_err(|e|e.to_string())?).map_err(|e|e.to_string())?;
    Ok(info)
}

#[tauri::command]
async fn get_loader_versions(minecraft_version: String, loader: String) -> Result<Vec<LoaderRelease>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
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
async fn get_pack_versions(pack: Pack, curseforge_key: String) -> Result<Vec<PackRelease>, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e| e.to_string())?;
    if pack.source == "Modrinth" {
        let data: Value = client.get(format!("https://api.modrinth.com/v2/project/{}/version", pack.id)).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        return Ok(data.as_array().into_iter().flatten().filter(|v| v.get("files").and_then(Value::as_array).map(|fs| fs.iter().any(|f| text(f,"filename").to_lowercase().ends_with(".mrpack"))).unwrap_or(false)).map(|v| {
            let deps=v.get("dependencies").unwrap_or(&Value::Null);
            let loader=["fabric-loader","forge","neoforge","quilt-loader"].iter().find_map(|k| { let x=text(deps,k); (!x.is_empty()).then_some(format!("{k} {x}")) }).unwrap_or_default();
            PackRelease { id:text(v,"id"), label:if text(v,"name").is_empty(){text(v,"version_number")}else{text(v,"name")}, game_version:v.get("game_versions").and_then(Value::as_array).and_then(|a|a.first()).and_then(Value::as_str).unwrap_or_default().into(), loader, loader_version:String::new(), released_at:text(v,"date_published") }
        }).collect());
    }
    if curseforge_key.trim().is_empty() { return Err("Verbinde CurseForge, um Pack-Versionen zu laden.".into()); }
    let data: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files?pageSize=50",pack.id)).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?;
    Ok(data.get("data").and_then(Value::as_array).into_iter().flatten().filter(|f|text(f,"fileName").to_lowercase().ends_with(".zip")).map(|f| {
        let id=f.get("id").map(Value::to_string).unwrap_or_default();
        let idx=f.get("sortableGameVersion").and_then(Value::as_array).and_then(|a|a.first()).unwrap_or(&Value::Null);
        let game=f.get("gameVersions").and_then(Value::as_array).and_then(|a|a.iter().find_map(Value::as_str).map(str::to_string)).unwrap_or_default();
        let loader=idx.get("gameVersion").and_then(Value::as_str).unwrap_or("").to_string();
        PackRelease { id, label:if text(f,"displayName").is_empty(){text(f,"fileName")}else{text(f,"displayName")}, game_version:game, loader, loader_version:String::new(), released_at:text(f,"fileDate") }
    }).collect())
}

async fn pack_archive_url(client: &reqwest::Client, pack: &Pack, key: &str, selected_id: &str) -> Result<String, String> {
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
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let result: Value = client.get(format!("https://api.curseforge.com/v1/mods/{}/files/{file_id}/download-url", pack.id)).header("x-api-key", key).send().await
                .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok(url); }
    }
    Err("CurseForge stellt kein direkt herunterladbares Modpack-Archiv bereit.".into())
}

fn extract_zip(bytes: &[u8], destination: &Path) -> Result<(), String> {
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(|e| format!("Pack-Archiv ist ungültig: {e}"))?;
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
        let relative = entry.enclosed_name().ok_or("Das Pack-Archiv enthält einen unsicheren Dateipfad.")?.to_path_buf();
        let target = destination.join(relative);
        if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let mut output = fs::File::create(&target).map_err(|e| e.to_string())?;
        std::io::copy(&mut entry, &mut output).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn copy_folder_contents(source: &Path, destination: &Path) -> Result<(), String> {
    if !source.exists() { return Ok(()); }
    fs::create_dir_all(destination).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(source).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let from = entry.path(); let to = destination.join(entry.file_name());
        if from.is_dir() { copy_folder_contents(&from, &to)?; }
        else if from.is_file() { fs::copy(from, to).map_err(|e| e.to_string())?; }
    }
    Ok(())
}

async fn import_modrinth_pack(client: &reqwest::Client, stage: &Path, instance_path: &Path) -> Result<(String, String), String> {
    let index_path = stage.join("modrinth.index.json");
    let index: Value = serde_json::from_slice(&fs::read(&index_path).map_err(|_| "Das Modrinth-Archiv enthält keine Indexdatei.")?).map_err(|e| e.to_string())?;
    let dependencies = index.get("dependencies").unwrap_or(&Value::Null);
    let minecraft = text(dependencies, "minecraft");
    let loader = ["fabric-loader", "forge", "neoforge", "quilt-loader"].iter().find_map(|name| {
        let value = text(dependencies, name); if value.is_empty() { None } else { Some(format!("{name} {value}")) }
    }).unwrap_or_default();
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    for file in index.get("files").and_then(Value::as_array).into_iter().flatten() {
        if text(file.get("env").unwrap_or(&Value::Null), "client") == "unsupported" { continue; }
        let relative = text(file, "path");
        let relative_path = Path::new(&relative);
        if relative.is_empty() || relative_path.is_absolute() || relative_path.components().any(|c| matches!(c, std::path::Component::ParentDir | std::path::Component::Prefix(_) | std::path::Component::RootDir)) {
            return Err("Das Modrinth-Archiv enthält einen unsicheren Dateipfad.".into());
        }
        let Some(url) = file.get("downloads").and_then(Value::as_array).and_then(|a| a.first()).and_then(Value::as_str) else { continue; };
        let target = minecraft_dir.join(relative_path);
        if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
        let response = client.get(url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        fs::write(target, bytes).map_err(|e| e.to_string())?;
    }
    copy_folder_contents(&stage.join("overrides"), &minecraft_dir)?;
    Ok((minecraft, loader))
}

async fn import_curseforge_pack(client: &reqwest::Client, stage: &Path, instance_path: &Path, key: &str) -> Result<(String, String), String> {
    if key.trim().is_empty() { return Err("Zum Installieren von CurseForge-Packs zuerst einen API-Key verbinden.".into()); }
    let manifest: Value = serde_json::from_slice(&fs::read(stage.join("manifest.json")).map_err(|_| "Das CurseForge-Archiv enthält keine manifest.json.")?).map_err(|e| e.to_string())?;
    let minecraft_dir = instance_path.join(".minecraft"); fs::create_dir_all(&minecraft_dir).map_err(|e| e.to_string())?;
    let overrides = text(&manifest, "overrides"); if !overrides.is_empty() { copy_folder_contents(&stage.join(overrides), &minecraft_dir)?; }
    let mods_dir = minecraft_dir.join("mods"); fs::create_dir_all(&mods_dir).map_err(|e| e.to_string())?;
    for file in manifest.get("files").and_then(Value::as_array).into_iter().flatten() {
        if file.get("required").and_then(Value::as_bool) == Some(false) { continue; }
        let project_id = file.get("projectID").map(Value::to_string).unwrap_or_default();
        let file_id = file.get("fileID").map(Value::to_string).unwrap_or_default();
        if project_id.is_empty() || file_id.is_empty() { continue; }
        let result: Value = client.get(format!("https://api.curseforge.com/v1/mods/{project_id}/files/{file_id}/download-url")).header("x-api-key", key).send().await
            .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
        let Some(url) = result.get("data").and_then(Value::as_str) else { continue; };
        let response = client.get(url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
        let bytes = response.bytes().await.map_err(|e| e.to_string())?;
        fs::write(mods_dir.join(format!("{project_id}-{file_id}.jar")), bytes).map_err(|e| e.to_string())?;
    }
    let minecraft = text(manifest.get("minecraft").unwrap_or(&Value::Null), "version");
    let loader = manifest.get("minecraft").and_then(|m| m.get("modLoaders")).and_then(Value::as_array).and_then(|a| a.first()).map(|v| text(v, "id")).unwrap_or_default();
    Ok((minecraft, loader))
}

#[tauri::command]
async fn install_pack(app: tauri::AppHandle, pack: Pack, instance_name: String, curseforge_key: String, pack_version_id: String) -> Result<InstanceInfo, String> {
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2 (modpack launcher)").build().map_err(|e| e.to_string())?;
    let url = pack_archive_url(&client, &pack, &curseforge_key, &pack_version_id).await?;
    let response = client.get(url).send().await.map_err(|e| format!("Pack-Download: {e}"))?.error_for_status().map_err(|e| e.to_string())?;
    let archive = response.bytes().await.map_err(|e| e.to_string())?;
    let mut instance = create_instance(app, instance_name, pack.version.clone(), pack.loader.clone(), String::new())?;
    let base = PathBuf::from(&instance.path);
    let stage = base.join(".modhaven-import");
    let result = async {
        extract_zip(&archive, &stage)?;
        let (version, loader) = if stage.join("modrinth.index.json").exists() {
            import_modrinth_pack(&client, &stage, &base).await?
        } else {
            import_curseforge_pack(&client, &stage, &base, &curseforge_key).await?
        };
        if !version.is_empty() { instance.version = version; }
        if !loader.is_empty() {
            let lower = loader.to_lowercase();
            let name = if lower.contains("neoforge") { "NeoForge" } else if lower.contains("fabric") { "Fabric" } else if lower.contains("quilt") { "Quilt" } else if lower.contains("forge") { "Forge" } else { "Modloader" };
            instance.loader_version = loader.split_whitespace().last().unwrap_or("").trim_start_matches("forge-").trim_start_matches("neoforge-").trim_start_matches("fabric-").trim_start_matches("quilt-").to_string();
            instance.loader = name.into();
        }
        instance.source = pack.source.clone();
        let metadata = serde_json::to_vec_pretty(&instance).map_err(|e| e.to_string())?;
        fs::write(base.join("modhaven-instance.json"), metadata).map_err(|e| e.to_string())?;
        fs::write(base.join("pack-info.txt"), format!("Minecraft: {}\nLoader: {}\nQuelle: {}\n", instance.version, instance.loader, instance.source)).map_err(|e| e.to_string())?;
        Ok::<(), String>(())
    }.await;
    let _ = fs::remove_dir_all(&stage);
    if let Err(error) = result { let _ = fs::remove_dir_all(&base); return Err(error); }
    Ok(instance)
}

async fn content_versions(client: &reqwest::Client, project: &Pack, version: &str, loader: &str, key: &str, kind: &str) -> Result<Vec<ContentRelease>,String> {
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
async fn get_content_versions(project:Pack, version:String, loader:String, curseforge_key:String, kind:String)->Result<Vec<ContentRelease>,String>{
    if !["mod","resourcepack","shader"].contains(&kind.as_str()){return Err("Unbekannter Inhaltstyp.".into());}
    let client=reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e|e.to_string())?;
    content_versions(&client,&project,&version,&loader.to_lowercase(),&curseforge_key,&kind).await
}

#[tauri::command]
async fn get_project_icon(source:String,project_id:String,curseforge_key:String)->Result<String,String>{
    let client=reqwest::Client::builder().user_agent("Modhaven/0.2").build().map_err(|e|e.to_string())?;
    let data:Value=if source=="Modrinth"{
        client.get(format!("https://api.modrinth.com/v2/project/{project_id}")).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    }else{
        if curseforge_key.trim().is_empty(){return Err("Für CurseForge-Icons wird ein API-Key benötigt.".into());}
        client.get(format!("https://api.curseforge.com/v1/mods/{project_id}")).header("x-api-key",curseforge_key).send().await.map_err(|e|e.to_string())?.error_for_status().map_err(|e|e.to_string())?.json().await.map_err(|e|e.to_string())?
    };
    let icon=if source=="Modrinth"{text(&data,"icon_url")}else{text(data.get("data").unwrap_or(&Value::Null).get("logo").unwrap_or(&Value::Null),"url")};
    if icon.is_empty(){Err("Für diesen Eintrag gibt es kein Icon.".into())}else{Ok(icon)}
}

async fn modrinth_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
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

async fn curseforge_mod_file(client: &reqwest::Client, id: &str, version: &str, loader: &str, key: &str, kind: &str, version_id:&str) -> Result<(String, String, String), String> {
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
        let mut url = text(file, "downloadUrl");
        if url.is_empty() {
            let file_id = file.get("id").map(Value::to_string).unwrap_or_default();
            let result: Value = client.get(format!("https://api.curseforge.com/v1/mods/{id}/files/{file_id}/download-url")).header("x-api-key", key).send().await
                .map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?.json().await.map_err(|e| e.to_string())?;
            url = result.get("data").and_then(Value::as_str).unwrap_or_default().to_string();
        }
        if !url.is_empty() { return Ok((url, name, file.get("id").map(Value::to_string).unwrap_or_default())); }
    }
    Err("CurseForge stellt für diese Mod keine passende JAR-Datei bereit.".into())
}

#[tauri::command]
async fn install_mod(app: tauri::AppHandle, instance_id: String, mod_project: Pack, version: String, loader: String, curseforge_key: String, kind: String, file_version_id: String, version_label: String, replace_file: String) -> Result<InstalledMod, String> {
    if instance_id.trim().is_empty() { return Err("Ungültige Instanz.".into()); }
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let instance_root = &base;
    if !instance_root.is_dir() { return Err("Instanzordner wurde nicht gefunden. Öffne die Instanz erneut.".into()); }
    fs::create_dir_all(&root).map_err(|e| format!("Zielordner konnte nicht erstellt werden: {e}"))?;
    let client = reqwest::Client::builder().user_agent("Modhaven/0.2 (mod manager)").build().map_err(|e| e.to_string())?;
    let (url, original_name, resolved_version_id) = if mod_project.source == "Modrinth" {
        modrinth_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &kind, &file_version_id).await?
    } else {
        curseforge_mod_file(&client, &mod_project.id, &version, if kind == "mod" { &loader } else { "" }, &curseforge_key, &kind, &file_version_id).await?
    };
    let response = client.get(&url).send().await.map_err(|e| format!("Mod-Download: {e}"))?.error_for_status().map_err(|e| e.to_string())?;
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
    let installed = InstalledMod { kind:kind.clone(), source: mod_project.source, id: mod_project.id, title: mod_project.title, file_name:file_name.clone(), url: mod_project.url, version_id:resolved_version_id, version_label:if version_label.trim().is_empty(){"Aktuelle Version".into()}else{version_label}, icon:mod_project.icon };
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

#[tauri::command]
fn remove_mod(app: tauri::AppHandle, instance_id: String, file_name: String, kind: String) -> Result<(), String> {
    let folder = match kind.as_str() { "mod" => "mods", "resourcepack" => "resourcepacks", "shader" => "shaderpacks", _ => return Err("Unbekannter Inhaltstyp.".into()) };
    let base=instance_path(&app,&instance_id)?;
    let root = base.join(".minecraft").join(folder);
    let safe_name = file_name.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | '(' | ')') { c } else { '_' }).collect::<String>();
    let path = root.join(safe_name);
    if path.exists() { fs::remove_file(path).map_err(|e| e.to_string())?; }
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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .on_page_load(|webview, payload| {
            if matches!(payload.event(), tauri::webview::PageLoadEvent::Started | tauri::webview::PageLoadEvent::Finished) {
                let host = payload.url().host_str().unwrap_or_default();
                let is_provider = host == "modrinth.com" || host.ends_with(".modrinth.com") || host == "curseforge.com" || host.ends_with(".curseforge.com");
                if is_provider {
                    let _ = webview.eval(r#"(() => {
                      if (window.top !== window.self) return;
                      const install = () => {
                        if (!document.documentElement) return;
                        if (document.getElementById('modhaven-return-bar')) return;
                        const bar = document.createElement('div'); bar.id = 'modhaven-return-bar';
                        bar.style.cssText = 'position:fixed;z-index:2147483647;top:0;left:0;right:0;height:48px;display:flex;align-items:center;padding:0 18px;background:#151b17;color:#eef4ed;border-bottom:1px solid #405143;font:600 13px Segoe UI,Arial,sans-serif;box-shadow:0 3px 14px #0008;box-sizing:border-box';
                        const button = document.createElement('button'); button.textContent = '←  Zurück zu Modhaven';
                        button.style.cssText = 'height:32px;padding:0 12px;border:1px solid #536a4e;border-radius:6px;background:#a8e88b;color:#172018;font:700 12px Segoe UI,Arial,sans-serif;cursor:pointer';
                        button.onclick = () => { if (history.length > 1) history.back(); else location.href = navigator.userAgent.includes('Windows') ? 'http://tauri.localhost/' : 'tauri://localhost/'; };
                        const label = document.createElement('span'); label.textContent = 'Modpack-Seite'; label.style.cssText = 'margin-left:14px;color:#aab7ac;font-size:11px';
                        bar.append(button,label); document.documentElement.appendChild(bar); document.documentElement.style.scrollPaddingTop = '52px'; if (document.body) document.body.style.paddingTop = '48px';
                      };
                      document.addEventListener('DOMContentLoaded', install, {once:true});
                      install();
                    })();"#);
                }
            }
        })
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![search_packs, search_mods, search_assets, get_loader_versions, get_minecraft_versions, get_content_versions, get_project_icon, get_pack_versions, get_storage_location, set_storage_location, create_instance, rename_instance, set_instance_icon, install_pack, install_mod, remove_mod, get_auth_status, save_microsoft_client_id, start_microsoft_login, poll_microsoft_login, test_microsoft_login, sign_out_microsoft, launch_instance])
        .run(tauri::generate_context!())
        .expect("error while running Modhaven");
}

