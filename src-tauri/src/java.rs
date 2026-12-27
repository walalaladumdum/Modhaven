//! Java-Suche und Mojang-Laufzeit.

use crate::*;

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct JavaInstallation { pub(crate) path: String, pub(crate) version: String, pub(crate) major: u32 }

pub(crate) fn required_java(version:&str)->u32 {
    let parts=version.split('.').filter_map(|v|v.parse::<u32>().ok()).collect::<Vec<_>>();
    let minor=parts.get(1).copied().unwrap_or(0); let patch=parts.get(2).copied().unwrap_or(0);
    if parts.first().copied().unwrap_or(1)>=26 {25} else if minor>=21 || (minor==20 && patch>=5) {21} else if minor>=18 {17} else if minor==17 {16} else {8}
}

/// Fallback-Namen der Mojang Java-Runtimes, falls die Version-JSON keine Komponente liefert.
/// Reihenfolge = bevorzugte Kandidaten (erster Treffer im Manifest gewinnt).
pub(crate) fn mojang_runtime_candidates(java_major: u32) -> &'static [&'static str] {
    match java_major {
        25.. => &["java-runtime-epsilon", "java-runtime-delta"],
        21..=24 => &["java-runtime-delta", "java-runtime-gamma"],
        17..=20 => &["java-runtime-gamma", "java-runtime-beta", "java-runtime-alpha"],
        16 => &["java-runtime-beta", "java-runtime-alpha", "java-runtime-gamma"],
        _ => &["jre-legacy", "java-runtime-alpha", "minecraft-java-exe"],
    }
}

/// Betriebssystem und Architektur in der Schreibweise von Adoptium (Eclipse Temurin).
fn adoptium_platform() -> Option<(&'static str, &'static str)> {
    let os = if cfg!(windows) { "windows" } else if cfg!(target_os = "macos") { "mac" } else if cfg!(target_os = "linux") { "linux" } else { return None };
    let arch = if cfg!(target_arch = "x86_64") { "x64" } else if cfg!(target_arch = "aarch64") { "aarch64" } else { return None };
    Some((os, arch))
}

fn managed_java8_dir(runtime_root: &Path) -> Option<PathBuf> {
    adoptium_platform().map(|(os, arch)| runtime_root.join("runtime").join(format!("temurin-8-{os}-{arch}")))
}

/// Das von Modhaven verwaltete Java 8 (Eclipse Temurin), falls schon heruntergeladen.
pub(crate) fn find_managed_java8(runtime_root: &Path) -> Option<PathBuf> {
    let dir = managed_java8_dir(runtime_root)?;
    let mut found = Vec::new();
    let mut visited = 0usize;
    collect_java_executables(&dir, 4, &mut visited, &mut found);
    found.into_iter().find(|path| inspect_java(path).is_some_and(|(_, major)| major == 8))
}

/// Lädt ein aktuelles Java 8 (Eclipse Temurin, JRE) von Adoptium und entpackt es nach `<Speicherort>/runtime/temurin-8-<System>-<Architektur>`.
/// Mojangs `jre-legacy` ist Java 8 Update 51 von 2015; dieses hier ist aktuell. Bei einem Fehler bleibt Mojangs Laufzeit als Ausweichlösung.
pub(crate) fn install_managed_java8(runtime_root: &Path) -> Result<PathBuf, String> {
    let (os, arch) = adoptium_platform().ok_or("Für dieses System gibt es kein Temurin 8.")?;
    let dir = managed_java8_dir(runtime_root).ok_or("Kein Zielordner.")?;
    let url = format!("https://api.adoptium.net/v3/binary/latest/8/ga/{os}/{arch}/jre/hotspot/normal/eclipse");
    let bytes = tauri::async_runtime::block_on(async {
        let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(900)).build().map_err(|e| e.to_string())?;
        let response = client.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
        response.bytes().await.map_err(|e| e.to_string())
    })?;
    let temp = dir.with_extension("tmp");
    let _ = fs::remove_dir_all(&temp);
    fs::create_dir_all(&temp).map_err(|e| e.to_string())?;
    if cfg!(windows) {
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).map_err(|e| e.to_string())?;
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            let Some(relative) = entry.enclosed_name() else { continue; };
            let target = temp.join(relative);
            if entry.is_dir() { fs::create_dir_all(&target).map_err(|e| e.to_string())?; continue; }
            if let Some(parent) = target.parent() { fs::create_dir_all(parent).map_err(|e| e.to_string())?; }
            let mut out = fs::File::create(&target).map_err(|e| e.to_string())?;
            std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        }
    } else {
        let archive = temp.with_extension("tar.gz");
        fs::write(&archive, &bytes).map_err(|e| e.to_string())?;
        let status = Command::new("tar").arg("-xzf").arg(&archive).arg("-C").arg(&temp).status().map_err(|e| format!("tar konnte nicht gestartet werden: {e}"))?;
        let _ = fs::remove_file(&archive);
        if !status.success() { let _ = fs::remove_dir_all(&temp); return Err("Das Java-Archiv konnte nicht entpackt werden.".into()); }
    }
    let _ = fs::remove_dir_all(&dir);
    fs::rename(&temp, &dir).map_err(|e| e.to_string())?;
    find_managed_java8(runtime_root).ok_or_else(|| "Das heruntergeladene Java 8 konnte nicht gestartet werden.".to_string())
}

/// Wählt einen existierenden Runtime-Namen aus dem Mojang-Manifest.
pub(crate) fn resolve_mojang_runtime_name(java_major: u32) -> Result<String, String> {
    let available = mc_launcher_core::runtime::get_jvm_runtimes()
        .map_err(|e| format!("Mojang Java-Runtime-Liste konnte nicht geladen werden: {e}"))?;
    for candidate in mojang_runtime_candidates(java_major) {
        if available.iter().any(|name| name == candidate) {
            return Ok((*candidate).to_string());
        }
    }
    // Letzter Fallback: irgendeine Runtime, deren Name zur Major-Version passt
    if let Some(name) = available.into_iter().find(|n| n.contains("delta") && java_major >= 21
        || n.contains("gamma") && java_major >= 17
        || n.contains("legacy") && java_major <= 8)
    {
        return Ok(name);
    }
    Err(format!(
        "Keine passende Mojang-Java-Runtime für Java {java_major} gefunden. Installiere bitte Java {java_major} manuell (z. B. Eclipse Temurin) und wähle den Pfad in den Instanz-Einstellungen."
    ))
}

/// Sucht unterhalb von `dir` nach Java-Installationen (Ordner mit bin/java[.exe]).
pub(crate) fn collect_java_executables(dir: &Path, depth: u32, visited: &mut usize, out: &mut Vec<PathBuf>) {
    let name = if cfg!(windows) { "java.exe" } else { "java" };
    let direct = dir.join("bin").join(name);
    if direct.is_file() { out.push(direct); return; }
    // Java 8 liegt oft unter <ordner>/jre/bin/java (z. B. Arch: /usr/lib/jvm/java-8-openjdk/jre/bin/java)
    let legacy = dir.join("jre").join("bin").join(name);
    if legacy.is_file() { out.push(legacy); return; }
    if depth == 0 || *visited > 300 { return; }
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) {
            *visited += 1;
            collect_java_executables(&entry.path(), depth - 1, visited, out);
        }
    }
}

pub(crate) fn java_installations_in(extra: Option<PathBuf>) -> Vec<JavaInstallation> {
    let executable = if cfg!(windows) { "where.exe" } else { "which" };
    let java_name = if cfg!(windows) { "java.exe" } else { "java" };
    let mut candidates = Command::new(executable).args(if cfg!(windows) { vec![java_name] } else { vec!["-a", java_name] }).output().ok()
        .filter(|output| output.status.success()).map(|output| String::from_utf8_lossy(&output.stdout).lines().map(PathBuf::from).collect::<Vec<_>>()).unwrap_or_default();
    if let Some(home) = std::env::var_os("JAVA_HOME") { candidates.push(PathBuf::from(home).join("bin").join(java_name)); }
    // Globaler Java-Ordner und übliche Installationsorte
    let mut roots: Vec<(PathBuf, u32)> = Vec::new();
    if let Some(dir) = extra { roots.push((dir, 3)); }
    if cfg!(windows) {
        for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
            if let Some(base) = std::env::var_os(variable) {
                let base = PathBuf::from(base);
                for sub in ["Java", "Eclipse Adoptium", "Microsoft", "Zulu", "Amazon Corretto", "BellSoft", "Semeru", "AdoptOpenJDK"] { roots.push((base.join(sub), 1)); }
            }
        }
        if let Some(appdata) = std::env::var_os("APPDATA") {
            let appdata = PathBuf::from(appdata);
            roots.push((appdata.join("ModrinthApp").join("meta").join("java_versions"), 1));
            roots.push((appdata.join(".minecraft").join("runtime"), 4));
        }
    } else {
        // Linux/macOS: Systemordner der Distributionen (Arch, Debian, Fedora, SDKMAN, IntelliJ, Launcher anderer Programme)
        for dir in ["/usr/lib/jvm", "/usr/lib64/jvm", "/usr/java", "/usr/local/java", "/opt/java", "/opt/jdk"] {
            roots.push((PathBuf::from(dir), 1));
        }
        if cfg!(target_os = "macos") { roots.push((PathBuf::from("/Library/Java/JavaVirtualMachines"), 3)); }
        if let Some(home) = std::env::var_os("HOME") {
            let home = PathBuf::from(home);
            for (sub, depth) in [(".sdkman/candidates/java", 1), (".jdks", 1), (".local/share/ModrinthApp/meta/java_versions", 1), (".local/share/PrismLauncher/java", 1), (".minecraft/runtime", 4)] {
                roots.push((home.join(sub), depth));
            }
        }
    }
    let mut visited = 0usize;
    for (root, depth) in roots { collect_java_executables(&root, depth, &mut visited, &mut candidates); }
    let mut found = Vec::new();
    for path in candidates {
        let path = if cfg!(windows) { path } else { fs::canonicalize(&path).unwrap_or(path) };
        let Some((raw, major)) = inspect_java(&path) else { continue; };
        let path_text = path.to_string_lossy().to_string();
        if found.iter().any(|entry: &JavaInstallation| entry.path.eq_ignore_ascii_case(&path_text)) { continue; }
        found.push(JavaInstallation { path: path_text, version: raw.to_string(), major });
    }
    found.sort_by(|a, b| b.major.cmp(&a.major).then_with(|| a.path.cmp(&b.path)));
    found
}

pub(crate) fn inspect_java(path: &Path) -> Option<(String, u32)> {
    static CACHE: OnceLock<Mutex<std::collections::HashMap<PathBuf, (String, u32)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(std::collections::HashMap::new()));
    if let Some(found) = cache.lock().ok().and_then(|c| c.get(path).cloned()) { return Some(found); }
    let result = inspect_java_uncached(path)?;
    if let Ok(mut c) = cache.lock() { c.insert(path.to_path_buf(), result.clone()); }
    Some(result)
}

pub(crate) fn inspect_java_uncached(path: &Path) -> Option<(String, u32)> {
    let mut command = Command::new(path);
    command.arg("-version");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x08000000);
    }
    let output = command.output().ok()?;
    if !output.status.success() { return None; }
    let version_text = format!("{}{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let raw = version_text.split("version ").nth(1)?.trim().trim_start_matches(['"', '\'']).split(['"', '\'', ' ', '\r', '\n']).next()?;
    let parts = raw.split('.').collect::<Vec<_>>();
    let major = if parts.first() == Some(&"1") { parts.get(1) } else { parts.first() }?.parse::<u32>().ok()?;
    Some((raw.to_string(), major))
}

pub(crate) fn find_compatible_java(major:u32, extra: Option<PathBuf>)->Result<PathBuf,String>{
    // Kleinste ausreichende Version wählen (z. B. Java 17 für Minecraft 1.20.1, nicht Java 21).
    java_installations_in(extra).into_iter().filter(|java| java.major >= major).min_by_key(|java| java.major).map(|java| PathBuf::from(java.path))
        .ok_or_else(||format!("Für Minecraft wird Java {major} oder neuer benötigt. Es wurde keine passende systemweite Java-Installation gefunden."))
}

#[tauri::command]
pub(crate) fn get_java_installations(app: tauri::AppHandle) -> Vec<JavaInstallation> { java_installations_in(java_folder_path(&app)) }

/// Globaler Java-Ordner (Einstellungen -> Java), gespeichert in modhaven-settings.json.
pub(crate) fn java_folder_path(app: &tauri::AppHandle) -> Option<PathBuf> {
    settings_text(app, "javaFolder").map(PathBuf::from)
}

#[tauri::command]
pub(crate) fn get_java_folder(app: tauri::AppHandle) -> String {
    java_folder_path(&app).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

#[tauri::command]
pub(crate) fn set_java_folder(app: tauri::AppHandle, folder: String) -> Result<Vec<JavaInstallation>, String> {
    let trimmed = folder.trim();
    if trimmed.is_empty() {
        settings_set(&app, "javaFolder", Value::String(String::new()))?;
    } else {
        if !Path::new(trimmed).is_dir() { return Err("Dieser Ordner existiert nicht.".into()); }
        settings_set(&app, "javaFolder", Value::String(trimmed.to_string()))?;
    }
    Ok(java_installations_in(java_folder_path(&app)))
}
