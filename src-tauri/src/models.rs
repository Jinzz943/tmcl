use serde::{Deserialize, Serialize};

use crate::game_settings::GameUserSettings;

fn inherit_game_settings_by_default() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CrateDependencyInfo {
    pub name: String,
    pub version: String,
    pub role: String,
    pub repository: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LauncherInfo {
    pub name: String,
    pub version: String,
    pub os: String,
    pub arch: String,
    pub data_dir: String,
    pub minecraft_dir: String,
    pub core_crates: Vec<CrateDependencyInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ModLoader {
    Vanilla,
    Fabric,
    Quilt,
    Forge,
    Neoforge,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceProfile {
    pub id: String,
    pub name: String,
    pub minecraft_version: String,
    pub loader: ModLoader,
    pub loader_version: String,
    pub memory_mb: u32,
    pub java_path: Option<String>,
    pub game_dir: String,
    pub created_at: u64,
    /// 为 true 时使用全局游戏设置；为 false 时使用 [`Self::game_settings`]。
    #[serde(default = "inherit_game_settings_by_default")]
    pub inherit_game_settings: bool,
    /// 关闭继承后保存的独立副本。重新开启继承时仍保留，便于再切回去。
    #[serde(default)]
    pub game_settings: Option<GameUserSettings>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateInstanceRequest {
    pub name: String,
    pub minecraft_version: String,
    pub loader: ModLoader,
    pub loader_version: Option<String>,
    pub memory_mb: Option<u32>,
    /// 缺省为 true：新实例跟随全局游戏设置。
    #[serde(default = "inherit_game_settings_by_default")]
    pub inherit_game_settings: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftVersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub version_type: String,
    pub url: String,
    pub release_time: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftVersionManifest {
    pub latest_release: String,
    pub latest_snapshot: String,
    pub versions: Vec<MinecraftVersionEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntimeInfo {
    pub path: String,
    pub version: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModrinthProjectSummary {
    pub id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub downloads: usize,
    pub icon_url: Option<String>,
}
