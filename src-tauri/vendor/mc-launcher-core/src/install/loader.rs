//! Loader profile writing and installer process helpers.

use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
};

use crate::{core::version::VersionJson, loader::LoaderKind, LauncherError, Result};

/// Returns the standard local path for a loader profile JSON.
pub fn loader_profile_path(minecraft_dir: impl AsRef<Path>, version_id: &str) -> PathBuf {
    minecraft_dir
        .as_ref()
        .join("versions")
        .join(version_id)
        .join(format!("{version_id}.json"))
}

/// Writes a loader profile JSON to `<minecraft_dir>/versions/<id>/<id>.json`.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if the profile has no `id`, the directory
/// cannot be created, or the profile cannot be serialized.
pub fn write_loader_profile(
    minecraft_dir: impl AsRef<Path>,
    profile: &VersionJson,
) -> Result<PathBuf> {
    let version_id = profile
        .id
        .as_deref()
        .ok_or_else(|| LauncherError::MissingField {
            context: "loader profile".to_string(),
            field: "id".to_string(),
        })?;
    let path = loader_profile_path(minecraft_dir, version_id);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(&path, serde_json::to_vec_pretty(profile)?)?;
    Ok(path)
}

/// Process inputs for a Java-based loader installer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallerInvocation {
    /// Loader family being installed.
    pub loader: LoaderKind,
    /// Java executable used to run the installer jar.
    pub java_executable: PathBuf,
    /// Downloaded installer jar path.
    pub installer_path: PathBuf,
    /// Minecraft directory passed to the installer.
    pub minecraft_dir: PathBuf,
}

/// Builds the argument list used to run a loader installer jar.
pub fn installer_command_args(invocation: &InstallerInvocation) -> Vec<String> {
    vec![
        "-jar".to_string(),
        invocation.installer_path.to_string_lossy().to_string(),
        "--installClient".to_string(),
        invocation.minecraft_dir.to_string_lossy().to_string(),
    ]
}

/// Liest `install_profile.json` aus einem Forge-Installer. Alte Installer (Minecraft bis 1.12.2) haben darin `install` und
/// `versionInfo` und kennen `--installClient` nicht.
fn read_install_profile(installer: &Path) -> Result<Option<serde_json::Value>> {
    let file = fs::File::open(installer)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| LauncherError::Io { source: std::io::Error::other(e.to_string()) })?;
    let Ok(mut entry) = archive.by_name("install_profile.json") else { return Ok(None); };
    let mut text = String::new();
    std::io::Read::read_to_string(&mut entry, &mut text)?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|e| LauncherError::Io { source: std::io::Error::other(e.to_string()) })?;
    Ok(Some(value))
}

/// `true`, wenn der Installer das alte Format (`versionInfo`, ohne `--installClient`) hat.
pub fn is_legacy_forge_installer(installer: &Path) -> bool {
    matches!(read_install_profile(installer), Ok(Some(profile)) if profile.get("versionInfo").is_some() && profile.get("install").is_some())
}

/// Installiert einen alten Forge-Installer (Minecraft bis 1.12.2) ohne Java-Prozess: schreibt das Versionsprofil
/// (`versionInfo`) unter `versions/<version_id>/` und legt die enthaltene Forge-Datei (`filePath`) in den Bibliotheksordner.
/// Die übrigen Bibliotheken lädt der Aufrufer danach über das Versionsprofil herunter.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if the installer cannot be read or the files cannot be written.
pub fn install_legacy_forge(installer: &Path, minecraft_dir: &Path, version_id: &str) -> Result<()> {
    let invalid = |what: &str| LauncherError::Io { source: std::io::Error::other(format!("Forge-Installer: {what}")) };
    let profile = read_install_profile(installer)?.ok_or_else(|| invalid("install_profile.json fehlt"))?;
    let mut info = profile.get("versionInfo").cloned().ok_or_else(|| invalid("versionInfo fehlt"))?;
    let install = profile.get("install").ok_or_else(|| invalid("install fehlt"))?;
    let file_path = install.get("filePath").and_then(|v| v.as_str()).ok_or_else(|| invalid("filePath fehlt"))?;
    let maven = install.get("path").and_then(|v| v.as_str()).ok_or_else(|| invalid("path fehlt"))?;
    // Forge-Datei in den Bibliotheksordner.
    let relative = crate::core::maven::MavenCoordinate::parse(maven)?.artifact_path();
    let destination = minecraft_dir.join("libraries").join(relative);
    if let Some(parent) = destination.parent() { fs::create_dir_all(parent)?; }
    let file = fs::File::open(installer)?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| LauncherError::Io { source: std::io::Error::other(e.to_string()) })?;
    {
        let mut entry = archive.by_name(file_path).map_err(|_| invalid("Forge-Datei im Installer nicht gefunden"))?;
        let mut out = fs::File::create(&destination)?;
        std::io::copy(&mut entry, &mut out)?;
    }
    // Versionsprofil unter der erwarteten ID ablegen.
    if let Some(object) = info.as_object_mut() { object.insert("id".to_string(), serde_json::Value::String(version_id.to_string())); }
    let directory = minecraft_dir.join("versions").join(version_id);
    fs::create_dir_all(&directory)?;
    fs::write(directory.join(format!("{version_id}.json")), serde_json::to_vec_pretty(&info).map_err(|e| LauncherError::Io { source: std::io::Error::other(e.to_string()) })?)?;
    Ok(())
}

/// Runs a Java-based loader installer.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if the installer process cannot be started
/// or exits with a non-zero status.
pub fn run_loader_installer(invocation: &InstallerInvocation) -> Result<()> {
    // Die Installer verlangen eine launcher_profiles.json im Zielordner.
    let profiles = invocation.minecraft_dir.join("launcher_profiles.json");
    if !profiles.is_file() {
        fs::create_dir_all(&invocation.minecraft_dir)?;
        fs::write(&profiles, br#"{"profiles":{},"settings":{},"version":3}"#)?;
    }
    // javaw.exe hat keine Konsole und liefert keine Fehlermeldungen: java.exe bevorzugen.
    let mut java = invocation.java_executable.clone();
    if java.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case("javaw.exe")) {
        let console = java.with_file_name("java.exe");
        if console.is_file() {
            java = console;
        }
    }
    let mut command = Command::new(&java);
    command
        .args(installer_command_args(invocation))
        .current_dir(&invocation.minecraft_dir);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000);
    }
    let output = command.output()?;
    if output.status.success() {
        return Ok(());
    }
    let combined = format!("{}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    let lines = combined.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>();
    let tail = lines[lines.len().saturating_sub(12)..].join(" | ");
    Err(LauncherError::InstallerFailed {
        loader: invocation.loader,
        status: output.status.code(),
        output: tail,
    })
}
