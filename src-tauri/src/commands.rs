use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, State};

use crate::curseforge::{self, CurseForgeStatus};
use crate::java_runtime::{
    DownloadProgressEvent, InstanceJavaOverride, JavaBuildPackage, JavaResolveRequest,
    JavaRuntimeConfig, JavaRuntimeEntry, JavaSelectionRef, MirrorRule, ProviderDescriptor,
    ResolvedJavaResult, VersionMatchResult, example_mirror_rules,
};
use crate::launcher;
use crate::marketplace::{self, ImportMarketplaceRequest, MarketplaceSearchRequest};
use crate::models::{
    CreateInstanceRequest, InstanceProfile, JavaRuntimeInfo, LauncherInfo,
    MinecraftVersionManifest, ModrinthProjectSummary,
};
use crate::state::LauncherState;

const JAVA_PROGRESS_EVENT: &str = "java-runtime-progress";

#[tauri::command]
pub fn get_launcher_info(state: State<'_, LauncherState>) -> LauncherInfo {
    state.info()
}

#[tauri::command]
pub async fn list_instances(
    state: State<'_, LauncherState>,
) -> Result<Vec<InstanceProfile>, String> {
    let guard = state.instances.lock().await;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn create_instance(
    state: State<'_, LauncherState>,
    request: CreateInstanceRequest,
) -> Result<InstanceProfile, String> {
    let trimmed_name = request.name.trim();
    if trimmed_name.is_empty() {
        return Err("Instance name cannot be empty".to_string());
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let safe_slug: String = trimmed_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();

    let id = format!("{safe_slug}-{now}");
    let game_dir = state.minecraft_dir.join("instances").join(&id);
    std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;

    let profile = InstanceProfile {
        id,
        name: trimmed_name.to_string(),
        minecraft_version: request.minecraft_version,
        loader: request.loader,
        loader_version: request.loader_version.unwrap_or_default(),
        memory_mb: request.memory_mb.unwrap_or(4096),
        java_path: None,
        game_dir: game_dir.to_string_lossy().to_string(),
        created_at: now,
    };

    let mut guard = state.instances.lock().await;
    guard.push(profile.clone());
    state.save_instances_sync(&guard)?;
    Ok(profile)
}

#[tauri::command]
pub async fn delete_instance(
    state: State<'_, LauncherState>,
    instance_id: String,
) -> Result<(), String> {
    let mut guard = state.instances.lock().await;
    let before_len = guard.len();
    guard.retain(|item| item.id != instance_id);
    if guard.len() == before_len {
        return Err(format!("Instance '{instance_id}' not found"));
    }
    state.save_instances_sync(&guard)?;
    Ok(())
}

#[tauri::command]
pub async fn fetch_minecraft_versions(
    state: State<'_, LauncherState>,
) -> Result<MinecraftVersionManifest, String> {
    launcher::fetch_mojang_versions(&state.http_client).await
}

#[tauri::command]
pub fn detect_java_runtimes(state: State<'_, LauncherState>) -> Vec<JavaRuntimeInfo> {
    state
        .java_manager
        .list_runtimes()
        .into_iter()
        .map(|rt| JavaRuntimeInfo {
            path: rt.path,
            version: match rt.major_version {
                Some(major) => format!("Java {major} ({}, {})", rt.full_version, rt.vendor),
                None => rt.full_version,
            },
            source: rt.source_detail,
        })
        .collect()
}

#[tauri::command]
pub fn java_list_runtimes(state: State<'_, LauncherState>) -> Vec<JavaRuntimeEntry> {
    state.java_manager.list_runtimes()
}

#[tauri::command]
pub fn java_verify_runtime(
    state: State<'_, LauncherState>,
    id_or_path: String,
) -> Result<JavaRuntimeEntry, String> {
    state
        .java_manager
        .verify_runtime(&id_or_path)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_get_config(state: State<'_, LauncherState>) -> JavaRuntimeConfig {
    state.java_manager.get_config()
}

#[tauri::command]
pub fn java_update_config(
    state: State<'_, LauncherState>,
    config: JavaRuntimeConfig,
) -> Result<JavaRuntimeConfig, String> {
    state
        .java_manager
        .update_config(config)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_list_providers(state: State<'_, LauncherState>) -> Vec<ProviderDescriptor> {
    state.java_manager.list_providers()
}

#[tauri::command]
pub async fn java_query_provider_builds(
    state: State<'_, LauncherState>,
    provider_id: String,
    major_version: u32,
) -> Result<Vec<JavaBuildPackage>, String> {
    state
        .java_manager
        .query_provider_builds(&provider_id, major_version)
        .await
        .map_err(|e| e.message)
}

#[tauri::command]
pub async fn java_install_runtime(
    app: AppHandle,
    state: State<'_, LauncherState>,
    major_version: u32,
    preferred_provider_id: Option<String>,
    task_id: Option<String>,
) -> Result<JavaRuntimeEntry, String> {
    let app_handle = app.clone();
    let cb: Arc<dyn Fn(DownloadProgressEvent) + Send + Sync> = Arc::new(move |evt| {
        let _ = app_handle.emit(JAVA_PROGRESS_EVENT, &evt);
    });
    state
        .java_manager
        .install_major_version(
            major_version,
            preferred_provider_id.as_deref(),
            task_id,
            Some(cb),
        )
        .await
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_cancel_install(state: State<'_, LauncherState>, task_id: String) -> bool {
    state.java_manager.cancel_install(&task_id)
}

#[tauri::command]
pub fn java_uninstall_runtime(
    state: State<'_, LauncherState>,
    runtime_id: String,
) -> Result<(), String> {
    state
        .java_manager
        .uninstall_managed_runtime(&runtime_id)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_add_manual_runtime(
    state: State<'_, LauncherState>,
    path: String,
) -> Result<JavaRuntimeEntry, String> {
    state
        .java_manager
        .add_manual_runtime(&path)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_remove_manual_runtime(
    state: State<'_, LauncherState>,
    path: String,
) -> Result<(), String> {
    state
        .java_manager
        .remove_manual_runtime(&path)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_set_global_default(
    state: State<'_, LauncherState>,
    selection: Option<JavaSelectionRef>,
) -> Result<JavaRuntimeConfig, String> {
    state
        .java_manager
        .set_global_default(selection)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_set_instance_override(
    state: State<'_, LauncherState>,
    instance_id: String,
    override_cfg: Option<InstanceJavaOverride>,
) -> Result<JavaRuntimeConfig, String> {
    state
        .java_manager
        .set_instance_override(instance_id, override_cfg)
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_match_minecraft_version(
    state: State<'_, LauncherState>,
    minecraft_version: String,
    loader: Option<String>,
) -> VersionMatchResult {
    state
        .java_manager
        .match_minecraft_version(&minecraft_version, loader.as_deref())
}

#[tauri::command]
pub async fn java_resolve_for_instance(
    app: AppHandle,
    state: State<'_, LauncherState>,
    request: JavaResolveRequest,
) -> Result<ResolvedJavaResult, String> {
    let app_handle = app.clone();
    let cb: Arc<dyn Fn(DownloadProgressEvent) + Send + Sync> = Arc::new(move |evt| {
        let _ = app_handle.emit(JAVA_PROGRESS_EVENT, &evt);
    });
    state
        .java_manager
        .resolve_java_for_minecraft(&request, Some(cb))
        .await
        .map_err(|e| e.message)
}

#[tauri::command]
pub fn java_example_mirror_rules() -> Vec<MirrorRule> {
    example_mirror_rules()
}

#[tauri::command]
pub async fn get_modrinth_project(
    state: State<'_, LauncherState>,
    id_or_slug: String,
) -> Result<ModrinthProjectSummary, String> {
    launcher::fetch_modrinth_project(&state.modrinth, id_or_slug.trim()).await
}

#[tauri::command]
pub async fn search_mod_marketplace(
    state: State<'_, LauncherState>,
    request: MarketplaceSearchRequest,
) -> Result<marketplace::MarketplaceSearchResponse, String> {
    if request.source.trim().eq_ignore_ascii_case("curseforge") {
        let key = state
            .curseforge_api_key
            .lock()
            .await
            .clone()
            .ok_or_else(|| "请先填写 CurseForge API 密钥".to_string())?;
        return curseforge::search_curseforge(&state.http_client, &key, request).await;
    }
    marketplace::search_marketplace(&state.http_client, request).await
}

#[tauri::command]
pub async fn curseforge_get_status(
    state: State<'_, LauncherState>,
) -> Result<CurseForgeStatus, String> {
    Ok(curseforge::status_of(
        &*state.curseforge_api_key.lock().await,
    ))
}

#[tauri::command]
pub async fn curseforge_set_api_key(
    state: State<'_, LauncherState>,
    api_key: String,
) -> Result<CurseForgeStatus, String> {
    let key = curseforge::normalize_api_key(&api_key)?;
    curseforge::validate_api_key(&state.http_client, &key).await?;
    curseforge::write_api_key(&state.data_dir, &key)?;
    let status = curseforge::status_of(&Some(key.clone()));
    *state.curseforge_api_key.lock().await = Some(key);
    Ok(status)
}

#[tauri::command]
pub async fn curseforge_clear_api_key(
    state: State<'_, LauncherState>,
) -> Result<CurseForgeStatus, String> {
    curseforge::clear_api_key(&state.data_dir)?;
    *state.curseforge_api_key.lock().await = None;
    Ok(curseforge::status_of(&None))
}

#[tauri::command]
pub async fn import_marketplace_project(
    state: State<'_, LauncherState>,
    request: ImportMarketplaceRequest,
) -> Result<marketplace::ImportMarketplaceResult, String> {
    let project_id = request.project_id.trim().to_string();
    if project_id.is_empty() {
        return Err("缺少项目 ID".into());
    }
    let instance_id = request.instance_id.trim().to_string();
    if instance_id.is_empty() {
        return Err("请选择要导入的实例".into());
    }
    let profile = {
        let guard = state.instances.lock().await;
        guard
            .iter()
            .find(|item| item.id == instance_id)
            .cloned()
            .ok_or_else(|| format!("找不到实例「{instance_id}」"))?
    };
    let cache = state.data_dir.join("cache");
    let source = request.source.trim().to_ascii_lowercase();
    match source.as_str() {
        "curseforge" => {
            let key = state
                .curseforge_api_key
                .lock()
                .await
                .clone()
                .ok_or_else(|| "请先填写 CurseForge API 密钥".to_string())?;
            curseforge::import_project(&state.http_client, &key, &profile, &cache, &project_id)
                .await
        }
        "modrinth" | "" => {
            marketplace::import_marketplace(
                &state.modrinth,
                &state.http_client,
                &profile,
                &cache,
                &project_id,
            )
            .await
        }
        _ => Err("不支持的市场来源".into()),
    }
}

#[tauri::command]
pub async fn launch_instance(
    state: State<'_, LauncherState>,
    instance_id: String,
    player_name: String,
) -> Result<String, String> {
    let trimmed_player = player_name.trim();
    if trimmed_player.is_empty() {
        return Err("Player name cannot be empty".to_string());
    }

    let profile = {
        let guard = state.instances.lock().await;
        guard
            .iter()
            .find(|item| item.id == instance_id)
            .cloned()
            .ok_or_else(|| format!("Instance '{instance_id}' not found"))?
    };

    launcher::launch_offline_instance(&profile, trimmed_player).await
}
