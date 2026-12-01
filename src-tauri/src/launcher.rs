use lighty_launcher::prelude::*;
use serde::Deserialize;

use crate::auth::{AccountKind, LaunchCredentials};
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

/// Launches a Minecraft instance with verified credentials (`username`, `uuid`, `accessToken`)
/// and injects JVM parameters (including `-javaagent:authlib-injector.jar=<API>` for external auth).
pub async fn launch_instance_with_auth(
    profile: &InstanceProfile,
    credentials: &LaunchCredentials,
) -> Result<String, String> {
    // Idempotent initialization in case LauncherState wasn't initialized first.
    let _ = AppState::init("TMCL");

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

    let user_profile = credentials.to_lighty_user_profile();

    let mut jvm_builder = instance
        .launch(&user_profile, JavaDistribution::Temurin)
        .with_jvm_options()
        .set("Xmx", format!("{}M", profile.memory_mb));

    for (key, value) in &credentials.jvm_options {
        jvm_builder = jvm_builder.set(key.clone(), value.clone());
    }

    let launch_builder = jvm_builder
        .done()
        .with_arguments()
        .set(KEY_USER_TYPE, credentials.user_type.clone())
        .set(KEY_LAUNCHER_NAME, "TMCL")
        .set(KEY_LAUNCHER_VERSION, env!("CARGO_PKG_VERSION"))
        .done();

    launch_builder
        .run()
        .await
        .map_err(|e| format!("Failed to launch Minecraft instance: {e}"))?;

    let mode_label = match credentials.kind {
        AccountKind::Microsoft => "微软正版 (MSA)",
        AccountKind::Offline => "离线模式 (Offline)",
        AccountKind::AuthlibInjector => "外置登录 (Authlib-Injector)",
    };

    Ok(format!(
        "实例「{}」({}) 已通过 {} 身份启动：{} [{}]",
        profile.name, profile.minecraft_version, mode_label, credentials.username, credentials.uuid
    ))
}
