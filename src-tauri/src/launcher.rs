use lighty_launcher::prelude::*;
use serde::Deserialize;

use crate::auth::{AccountType, PreparedLaunchAuth};
use crate::models::{
    InstanceProfile, MinecraftVersionEntry, MinecraftVersionManifest, ModLoader,
    ModrinthProjectSummary,
};

const MOJANG_VERSION_MANIFEST_V2: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

#[derive(Debug, Deserialize)]
struct MojangManifestRaw {
    latest: MojangLatestRaw,
    versions: Vec<MojangVersionRaw>,
}

#[derive(Debug, Deserialize)]
struct MojangLatestRaw {
    release: String,
    snapshot: String,
}

#[derive(Debug, Deserialize)]
struct MojangVersionRaw {
    id: String,
    #[serde(rename = "type")]
    version_type: String,
    url: String,
    #[serde(rename = "releaseTime")]
    release_time: String,
}

pub async fn fetch_mojang_versions(
    client: &reqwest::Client,
) -> Result<MinecraftVersionManifest, String> {
    let raw = client
        .get(MOJANG_VERSION_MANIFEST_V2)
        .send()
        .await
        .map_err(|e| format!("Failed to fetch Mojang version manifest: {e}"))?
        .error_for_status()
        .map_err(|e| format!("Mojang manifest HTTP error: {e}"))?
        .json::<MojangManifestRaw>()
        .await
        .map_err(|e| format!("Failed to parse Mojang manifest: {e}"))?;

    Ok(MinecraftVersionManifest {
        latest_release: raw.latest.release,
        latest_snapshot: raw.latest.snapshot,
        versions: raw
            .versions
            .into_iter()
            .map(|v| MinecraftVersionEntry {
                id: v.id,
                version_type: v.version_type,
                url: v.url,
                release_time: v.release_time,
            })
            .collect(),
    })
}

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

pub async fn launch_authenticated_instance(
    profile: &InstanceProfile,
    prepared_auth: &PreparedLaunchAuth,
) -> Result<String, String> {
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

    let mut jvm_builder = instance
        .launch(&prepared_auth.user_profile, JavaDistribution::Temurin)
        .with_jvm_options()
        .set("Xmx", format!("{}M", profile.memory_mb));

    for (key, value) in &prepared_auth.jvm_options {
        jvm_builder = jvm_builder.set(key.clone(), value.clone());
    }

    let launch_builder = jvm_builder.done();
    let launch_builder = if let Some(ref user_type) = prepared_auth.user_type_override {
        launch_builder
            .with_arguments()
            .set(KEY_USER_TYPE, user_type.clone())
            .done()
    } else {
        launch_builder
    };

    launch_builder
        .run()
        .await
        .map_err(|e| format!("Failed to launch Minecraft instance: {e}"))?;

    let mode_label = match prepared_auth.account.account_type {
        AccountType::Offline => "离线模式".to_string(),
        AccountType::Microsoft => "微软正版".to_string(),
        AccountType::AuthlibInjector => format!(
            "外置登录 ({})",
            prepared_auth
                .account
                .yggdrasil_server_name
                .as_deref()
                .unwrap_or("第三方皮肤站")
        ),
    };

    Ok(format!(
        "实例「{}」({}) 已通过 {} 为玩家 {} 启动完成",
        profile.name, profile.minecraft_version, mode_label, prepared_auth.account.username
    ))
}
