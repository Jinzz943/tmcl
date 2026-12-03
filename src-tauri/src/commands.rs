use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, State};

use crate::client_download::{ClientDownloadConfig, ClientDownloadProgress, InstalledClient};
use crate::game_settings::{
    self, GameUserSettings, GlobalGameSettingsUpdate, InstanceGameSettingsUpdate,
    InstanceGameSettingsView, UpdateInstanceGameSettingsRequest,
};
use crate::java_runtime::{
    DownloadProgressEvent, InstanceJavaOverride, JavaBuildPackage, JavaResolveRequest,
    JavaRuntimeConfig, JavaRuntimeEntry, JavaSelectionRef, MirrorRule, ProviderDescriptor,
    ResolvedJavaResult, VersionMatchResult, example_mirror_rules,
};
use crate::launcher;
use crate::models::{
    CreateInstanceRequest, InstanceProfile, JavaRuntimeInfo, LauncherInfo,
    MinecraftVersionManifest, ModrinthProjectSummary,
};
use crate::state::LauncherState;

const JAVA_PROGRESS_EVENT: &str = "java-runtime-progress";
const CLIENT_DOWNLOAD_PROGRESS_EVENT: &str = "client-download-progress";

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

    let global_settings = state.game_settings.lock().await.clone();
    let inherit_game_settings = request.inherit_game_settings;
    let instance_game_settings = if inherit_game_settings {
        None
    } else {
        Some(global_settings.clone())
    };
    game_settings::apply_to_game_dir(
        &game_dir,
        instance_game_settings.as_ref().unwrap_or(&global_settings),
    )?;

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
        inherit_game_settings,
        game_settings: instance_game_settings,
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
pub async fn get_global_game_settings(
    state: State<'_, LauncherState>,
) -> Result<GameUserSettings, String> {
    Ok(state.game_settings.lock().await.clone())
}

#[tauri::command]
pub async fn update_global_game_settings(
    state: State<'_, LauncherState>,
    settings: GameUserSettings,
) -> Result<GlobalGameSettingsUpdate, String> {
    let settings = settings.normalized();
    {
        let mut guard = state.game_settings.lock().await;
        *guard = settings.clone();
        game_settings::save_global(&state.data_dir, &settings)?;
    }
    let instances = state.instances.lock().await.clone();
    let (applied_instance_count, failed_instances) =
        game_settings::apply_to_inheriting(&instances, &settings);
    Ok(GlobalGameSettingsUpdate {
        settings,
        applied_instance_count,
        failed_instances,
    })
}

#[tauri::command]
pub async fn get_instance_game_settings(
    state: State<'_, LauncherState>,
    instance_id: String,
) -> Result<InstanceGameSettingsView, String> {
    let global = state.game_settings.lock().await.clone();
    let instances = state.instances.lock().await;
    let profile = instances
        .iter()
        .find(|item| item.id == instance_id)
        .ok_or_else(|| format!("找不到游戏实例「{instance_id}」"))?;
    Ok(game_settings::build_view(profile, &global))
}

#[tauri::command]
pub async fn update_instance_game_settings(
    state: State<'_, LauncherState>,
    request: UpdateInstanceGameSettingsRequest,
) -> Result<InstanceGameSettingsUpdate, String> {
    let global = state.game_settings.lock().await.clone();
    let mut instances = state.instances.lock().await;
    let Some(index) = instances
        .iter()
        .position(|item| item.id == request.instance_id)
    else {
        return Err(format!("找不到游戏实例「{}」", request.instance_id));
    };
    let original = instances[index].clone();
    let settings_to_apply = game_settings::assign_instance_settings(
        &mut instances[index],
        &global,
        request.inherit,
        request.settings,
    );
    if let Err(err) = state.save_instances_sync(&instances) {
        instances[index] = original;
        return Err(err);
    }
    let updated = instances[index].clone();
    if let Err(err) = game_settings::apply_to_game_dir(
        std::path::Path::new(&updated.game_dir),
        &settings_to_apply,
    ) {
        instances[index] = original;
        let _ = state.save_instances_sync(&instances);
        return Err(err);
    }
    Ok(InstanceGameSettingsUpdate {
        instance: updated.clone(),
        view: game_settings::build_view(&updated, &global),
    })
}

#[tauri::command]
pub async fn fetch_minecraft_versions(
    state: State<'_, LauncherState>,
) -> Result<MinecraftVersionManifest, String> {
    state.client_downloads.fetch_manifest().await
}

#[tauri::command]
pub fn get_client_download_config(state: State<'_, LauncherState>) -> ClientDownloadConfig {
    state.client_downloads.get_config()
}

#[tauri::command]
pub fn update_client_download_config(
    state: State<'_, LauncherState>,
    config: ClientDownloadConfig,
) -> Result<ClientDownloadConfig, String> {
    state.client_downloads.update_config(config)
}

#[tauri::command]
pub fn list_installed_clients(state: State<'_, LauncherState>) -> Vec<InstalledClient> {
    state.client_downloads.list_installed()
}

#[tauri::command]
pub async fn download_minecraft_client(
    app: AppHandle,
    state: State<'_, LauncherState>,
    version_id: String,
    task_id: Option<String>,
) -> Result<InstalledClient, String> {
    let app_handle = app.clone();
    let progress = std::sync::Arc::new(move |event: ClientDownloadProgress| {
        let _ = app_handle.emit(CLIENT_DOWNLOAD_PROGRESS_EVENT, &event);
    });
    state
        .client_downloads
        .download_version(&version_id, task_id, Some(progress))
        .await
}

#[tauri::command]
pub fn cancel_client_download(state: State<'_, LauncherState>, task_id: String) -> bool {
    state.client_downloads.cancel(&task_id)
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
pub async fn launch_instance(
    state: State<'_, LauncherState>,
    instance_id: String,
    player_name: String,
) -> Result<String, String> {
    let trimmed_player = player_name.trim();
    if trimmed_player.is_empty() {
        return Err("Player name cannot be empty".to_string());
    }

    let global_settings = state.game_settings.lock().await.clone();
    let profile = {
        let guard = state.instances.lock().await;
        guard
            .iter()
            .find(|item| item.id == instance_id)
            .cloned()
            .ok_or_else(|| format!("Instance '{instance_id}' not found"))?
    };
    let settings = game_settings::effective_settings(&profile, &global_settings).clone();

    launcher::launch_offline_instance(&profile, trimmed_player, &settings).await
}
