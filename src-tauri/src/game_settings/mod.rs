//! 全局游戏设置，以及实例对它的继承关系。
//!
//! 每个实例默认 `inherit_game_settings = true`，生效值就是全局设置。
//! 关闭继承后，实例保存自己的一份 [`GameUserSettings`]，之后不再跟随全局变更。
//! 无论哪种来源，启动前都会把生效值合并写入该实例目录的 `options.txt`。

mod model;
mod options;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;

use serde::Serialize;

pub use model::{
    ChatVisibility, CloudsMode, GameUserSettings, GlobalGameSettingsUpdate, GraphicsMode,
    InstanceGameSettingsView, NarratorMode, ParticleMode, UpdateInstanceGameSettingsRequest,
};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceGameSettingsUpdate {
    pub instance: InstanceProfile,
    pub view: InstanceGameSettingsView,
}
pub use options::apply_to_game_dir;

use crate::models::InstanceProfile;

pub const FILE_NAME: &str = "game_settings.json";

pub fn load_global(data_dir: &Path) -> GameUserSettings {
    let path = data_dir.join(FILE_NAME);
    let Ok(raw) = fs::read_to_string(path) else {
        return GameUserSettings::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

pub fn save_global(data_dir: &Path, settings: &GameUserSettings) -> Result<(), String> {
    let path = data_dir.join(FILE_NAME);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("创建配置目录失败: {err}"))?;
    }
    let content = serde_json::to_string_pretty(settings)
        .map_err(|err| format!("序列化全局游戏设置失败: {err}"))?;
    fs::write(path, content).map_err(|err| format!("保存全局游戏设置失败: {err}"))
}

pub fn effective_settings<'a>(
    profile: &'a InstanceProfile,
    global: &'a GameUserSettings,
) -> &'a GameUserSettings {
    if profile.inherit_game_settings {
        global
    } else {
        profile.game_settings.as_ref().unwrap_or(global)
    }
}

pub fn build_view(
    profile: &InstanceProfile,
    global: &GameUserSettings,
) -> InstanceGameSettingsView {
    InstanceGameSettingsView {
        instance_id: profile.id.clone(),
        inherit: profile.inherit_game_settings,
        effective: effective_settings(profile, global).clone(),
        custom: profile.game_settings.clone(),
    }
}

/// 更新实例的继承开关。关闭继承且没有给出设置时，用当前全局设置做一份独立副本。
/// 重新打开继承时，保留已有的独立副本，但立即生效的是全局设置。
pub fn assign_instance_settings(
    profile: &mut InstanceProfile,
    global: &GameUserSettings,
    inherit: bool,
    settings: Option<GameUserSettings>,
) -> GameUserSettings {
    if inherit {
        profile.inherit_game_settings = true;
        return global.clone();
    }
    let custom = settings
        .or_else(|| profile.game_settings.clone())
        .unwrap_or_else(|| global.clone())
        .normalized();
    profile.inherit_game_settings = false;
    profile.game_settings = Some(custom.clone());
    custom
}

pub fn apply_to_inheriting(
    instances: &[InstanceProfile],
    global: &GameUserSettings,
) -> (u32, Vec<String>) {
    let mut applied = 0;
    let mut failed = Vec::new();
    for profile in instances {
        if !profile.inherit_game_settings {
            continue;
        }
        match apply_to_game_dir(Path::new(&profile.game_dir), global) {
            Ok(()) => applied += 1,
            Err(err) => failed.push(format!("{}: {err}", profile.name)),
        }
    }
    (applied, failed)
}
