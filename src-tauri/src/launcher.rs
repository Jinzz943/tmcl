use std::path::Path;

use lighty_launcher::prelude::*;

use crate::game_settings::{self, GameUserSettings};
use crate::models::{InstanceProfile, ModLoader, ModrinthProjectSummary};

pub async fn fetch_modrinth_project(
    modrinth: &ferinth::Ferinth<()>,
    id_or_slug: &str,
) -> Result<ModrinthProjectSummary, String> {
    let project = modrinth
        .project_get(id_or_slug)
        .await
        .map_err(|e| format!("Modrinth API error: {e}"))?;

    Ok(ModrinthProjectSummary {
        id: project.id,
        slug: project.slug,
        title: project.title,
        description: project.description,
        downloads: project.downloads,
        icon_url: project.icon_url.map(|u| u.to_string()),
    })
}

pub async fn launch_offline_instance(
    profile: &InstanceProfile,
    player_name: &str,
    settings: &GameUserSettings,
) -> Result<String, String> {
    // 游戏从 --gameDir 读取 options.txt，因此先把生效设置写入实例目录。
    game_settings::apply_to_game_dir(Path::new(&profile.game_dir), settings)?;

    AppState::init("TMCL").map_err(|e| format!("Failed to initialize LightyLauncher: {e}"))?;

    let loader = match profile.loader {
        ModLoader::Vanilla => Loader::Vanilla,
        ModLoader::Fabric => Loader::Fabric,
        ModLoader::Quilt => Loader::Quilt,
        ModLoader::Forge => Loader::Forge,
        ModLoader::Neoforge => Loader::NeoForge,
    };

    let mut instance = VersionBuilder::new(
        &profile.name,
        loader,
        &profile.loader_version,
        &profile.minecraft_version,
    );

    let mut auth = OfflineAuth::new(player_name);
    let user_profile = auth
        .authenticate()
        .await
        .map_err(|e| format!("Offline authentication failed: {e}"))?;

    instance
        .launch(&user_profile, JavaDistribution::Temurin)
        .with_arguments()
        .set(KEY_GAME_DIRECTORY, profile.game_dir.as_str())
        .done()
        .run()
        .await
        .map_err(|e| format!("Failed to launch Minecraft instance: {e}"))?;

    Ok(format!(
        "Instance '{}' ({}) finished launching for {}",
        profile.name, profile.minecraft_version, player_name
    ))
}
