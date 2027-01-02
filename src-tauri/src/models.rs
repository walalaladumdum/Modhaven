//! Gemeinsame Datentypen (an die Oberfläche gesendet oder aus Dateien gelesen).

use crate::*;

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuthProfile { pub(crate) id: String, pub(crate) name: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MinecraftSkin { pub(crate) id: String, pub(crate) state: String, pub(crate) url: String, pub(crate) variant: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MinecraftCape { pub(crate) id: String, pub(crate) state: String, pub(crate) url: String, pub(crate) alias: String }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MinecraftCosmetics { pub(crate) skins: Vec<MinecraftSkin>, pub(crate) capes: Vec<MinecraftCape> }

#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub(crate) struct LaunchSettings {
    pub(crate) pre_command: String,
    pub(crate) post_command: String,
    pub(crate) wrapper_command: String,
    pub(crate) environment_variables: BTreeMap<String, String>,
    pub(crate) hide_window_when_game_runs: bool,
    pub(crate) java_args: String,
    pub(crate) mangohud: bool,
    pub(crate) gamemode: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AuthStatus { pub(crate) client_id: String, pub(crate) profile: Option<AuthProfile>, pub(crate) connected: bool }

#[derive(Deserialize)]
pub(crate) struct DeviceCodeResponse { pub(crate) device_code: String, pub(crate) user_code: String, pub(crate) verification_uri: String, pub(crate) message: String, pub(crate) interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceLoginStart { pub(crate) device_code: String, pub(crate) user_code: String, pub(crate) verification_uri: String, pub(crate) message: String, pub(crate) interval: u64 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DeviceLoginPoll { pub(crate) status: String, pub(crate) profile: Option<AuthProfile> }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Pack {
    pub(crate) source: String,
    pub(crate) id: String,
    pub(crate) slug: String,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) icon: String,
    pub(crate) url: String,
    pub(crate) downloads: u64,
    pub(crate) version: String,
    pub(crate) loader: String,
    pub(crate) score: u64,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstalledMod {
    #[serde(default = "default_content_kind")]
    pub(crate) kind: String,
    pub(crate) source: String,
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) file_name: String,
    pub(crate) url: String,
    #[serde(default)]
    pub(crate) version_id: String,
    #[serde(default)]
    pub(crate) version_label: String,
    #[serde(default)]
    pub(crate) icon: String,
    #[serde(default = "default_enabled")]
    pub(crate) enabled: bool,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstanceInfo {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) version: String,
    pub(crate) loader: String,
    #[serde(default)]
    pub(crate) loader_version: String,
    #[serde(default)]
    pub(crate) project_id: String,
    #[serde(default)]
    pub(crate) pack_version_id: String,
    #[serde(default)]
    pub(crate) pack_version_label: String,
    #[serde(default)]
    pub(crate) pack_source: String,
    #[serde(default)]
    pub(crate) java_path: String,
    #[serde(default = "default_min_memory")]
    pub(crate) min_memory_mb: u32,
    #[serde(default = "default_max_memory")]
    pub(crate) max_memory_mb: u32,
    #[serde(default = "default_auto_memory")]
    pub(crate) auto_memory: bool,
    #[serde(default)]
    pub(crate) author_memory_mb: Option<u32>,
    pub(crate) source: String,
    pub(crate) path: String,
    pub(crate) mods: Vec<InstalledMod>,
    #[serde(default)]
    pub(crate) icon: String,
    #[serde(default)]
    pub(crate) pre_command: String,
    #[serde(default)]
    pub(crate) post_command: String,
    #[serde(default)]
    pub(crate) wrapper_command: String,
    #[serde(default)]
    pub(crate) mangohud: bool,
    #[serde(default)]
    pub(crate) gamemode: bool,
    #[serde(default)]
    pub(crate) java_args: String,
    #[serde(default)]
    pub(crate) sync_options: bool,
    #[serde(default)]
    pub(crate) environment_variables: BTreeMap<String, String>,
    #[serde(default = "default_display_mode")]
    pub(crate) display_mode: String,
    #[serde(default = "default_window_width")]
    pub(crate) window_width: u32,
    #[serde(default = "default_window_height")]
    pub(crate) window_height: u32,
    #[serde(default)]
    pub(crate) play_time_seconds: u64,
}

pub(crate) fn default_enabled() -> bool { true }

pub(crate) fn default_min_memory() -> u32 { 1024 }

pub(crate) fn default_max_memory() -> u32 { 4096 }

pub(crate) fn default_auto_memory() -> bool { true }

pub(crate) fn default_display_mode() -> String { "default".into() }

pub(crate) fn default_window_width() -> u32 { 1280 }

pub(crate) fn default_window_height() -> u32 { 720 }

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PackUpdate { pub(crate) instance_id: String, pub(crate) current_label: String, pub(crate) latest_label: String, pub(crate) game_version: String, pub(crate) loader: String }

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PackRelease {
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) game_version: String,
    pub(crate) loader: String,
    pub(crate) loader_version: String,
    pub(crate) released_at: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LoaderRelease {
    pub(crate) version: String,
    pub(crate) recommended: bool,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct MinecraftRelease { pub(crate) id: String, pub(crate) release_time: String }

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContentRelease { pub(crate) id: String, pub(crate) label: String, pub(crate) file_name: String }

pub(crate) fn default_content_kind() -> String { "mod".into() }
