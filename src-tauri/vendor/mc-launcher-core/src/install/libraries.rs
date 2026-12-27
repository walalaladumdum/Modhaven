//! Library download planning.

use std::path::Path;

use crate::{
    core::{
        maven::MavenCoordinate,
        rules::{evaluate_rules, FeatureSet},
        version::{Library, LibraryArtifact},
    },
    net::download::{Checksum, DownloadTask},
    platform::Platform,
    Result,
};

/// Plans library and native-classifier downloads for the current platform.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if a library coordinate cannot be parsed.
pub fn plan_library_downloads(
    libraries: &[Library],
    minecraft_dir: &Path,
) -> Result<Vec<DownloadTask>> {
    plan_library_downloads_for_platform(libraries, minecraft_dir, Platform::current())
}

/// Plans library and native-classifier downloads for an explicit platform.
///
/// # Errors
///
/// Returns [`crate::LauncherError`] if a library coordinate cannot be parsed.
pub fn plan_library_downloads_for_platform(
    libraries: &[Library],
    minecraft_dir: &Path,
    platform: Platform,
) -> Result<Vec<DownloadTask>> {
    let mut tasks = Vec::new();
    for library in libraries {
        if !evaluate_rules(&library.rules, platform, &FeatureSet::default()) {
            continue;
        }
        if let Some(downloads) = &library.downloads {
            if let Some(artifact) = &downloads.artifact {
                tasks.push(download_task(library, artifact, minecraft_dir));
            }
            if let Some(classifier) = native_classifier(library, platform) {
                if let Some(artifact) = downloads.classifiers.get(&classifier) {
                    tasks.push(download_task(library, artifact, minecraft_dir));
                }
            }
        } else if library.natives.is_none() {
            // Fabric/Quilt libraries only have `name` + `url` (Maven base URL)
            // and no `downloads` block, so build the download from the coordinate.
            // Alte Forge-Profile (bis 1.12.2): ohne `url` gilt der Mojang-Bibliotheksserver; die Forge-Datei selbst liegt schon da.
            let relative_default = MavenCoordinate::parse(&library.name)?.artifact_path();
            let missing_default = library.url.is_none() && !minecraft_dir.join("libraries").join(&relative_default).is_file();
            let fallback = if missing_default { Some("https://libraries.minecraft.net/".to_string()) } else { None };
            if let Some(base) = library.url.as_ref().or(fallback.as_ref()) {
                let base = &base.replace("http://files.minecraftforge.net/maven", "https://maven.minecraftforge.net").replace("https://files.minecraftforge.net/maven", "https://maven.minecraftforge.net");
                let relative = MavenCoordinate::parse(&library.name)?.artifact_path();
                let url = format!(
                    "{}/{}",
                    base.trim_end_matches('/'),
                    relative.to_string_lossy().replace('\\', "/")
                );
                tasks.push(DownloadTask {
                    checksum: Some(Checksum::RemoteSha1(format!("{url}.sha1"))),
                    url,
                    destination: minecraft_dir.join("libraries").join(&relative),
                    label: library.name.clone(),
                });
            }
        }
    }
    Ok(tasks)
}

fn download_task(
    library: &Library,
    artifact: &LibraryArtifact,
    minecraft_dir: &Path,
) -> DownloadTask {
    DownloadTask {
        url: artifact.url.clone(),
        destination: minecraft_dir.join("libraries").join(&artifact.path),
        checksum: Some(Checksum::Sha1(artifact.sha1.clone())),
        label: library.name.clone(),
    }
}

fn native_classifier(library: &Library, platform: Platform) -> Option<String> {
    library
        .natives
        .as_ref()?
        .get(platform.minecraft_os_name())
        .map(|classifier| {
            classifier.replace("${arch}", if platform.is_32_bit() { "32" } else { "64" })
        })
}
