use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, State};

use crate::auth::{
    AccountSummary, AccountsSnapshot, AuthConfig, AuthlibInjectorStatus, MicrosoftDeviceCodeStart,
    MicrosoftLoginProgressEvent, MicrosoftProgressCallback, YggdrasilLoginResult,
    YggdrasilServerInfo,
};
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
const PLAYTIME_UPDATED_EVENT: &str = "playtime-updated";
const AUTH_MICROSOFT_PROGRESS_EVENT: &str = "auth-microsoft-progress";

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
        playtime_seconds: 0,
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

// ============================================================================
// 账号与统一登录认证 IPC 命令（离线 / 微软正版 / 第三方皮肤站）
// ============================================================================

#[tauri::command]
pub async fn auth_get_snapshot(state: State<'_, LauncherState>) -> Result<AccountsSnapshot, String> {
    Ok(state.auth_manager.get_snapshot().await)
}

#[tauri::command]
pub async fn auth_get_config(state: State<'_, LauncherState>) -> Result<AuthConfig, String> {
    Ok(state.auth_manager.get_auth_config().await)
}

#[tauri::command]
pub async fn auth_update_config(
    state: State<'_, LauncherState>,
    config: AuthConfig,
) -> Result<AuthConfig, String> {
    state.auth_manager.update_auth_config(config).await
}

#[tauri::command]
pub async fn auth_add_offline_account(
    state: State<'_, LauncherState>,
    username: String,
    custom_uuid: Option<String>,
) -> Result<AccountSummary, String> {
    state
        .auth_manager
        .add_offline_account(&username, custom_uuid.as_deref())
        .await
}

#[tauri::command]
pub async fn auth_update_offline_account(
    state: State<'_, LauncherState>,
    account_id: String,
    username: String,
    custom_uuid: Option<String>,
) -> Result<AccountSummary, String> {
    state
        .auth_manager
        .update_offline_account(&account_id, &username, custom_uuid.as_deref())
        .await
}

#[tauri::command]
pub async fn auth_set_active_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<AccountsSnapshot, String> {
    state.auth_manager.set_active_account(&account_id).await
}

#[tauri::command]
pub async fn auth_remove_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<AccountsSnapshot, String> {
    state.auth_manager.remove_account(&account_id).await
}

#[tauri::command]
pub async fn auth_refresh_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<AccountSummary, String> {
    state.auth_manager.refresh_account(&account_id).await
}

#[tauri::command]
pub async fn auth_microsoft_start_device_code(
    state: State<'_, LauncherState>,
    client_id: Option<String>,
) -> Result<MicrosoftDeviceCodeStart, String> {
    state.auth_manager.start_microsoft_login(client_id).await
}

#[tauri::command]
pub async fn auth_microsoft_complete_login(
    app: AppHandle,
    state: State<'_, LauncherState>,
    flow_id: String,
) -> Result<AccountSummary, String> {
    let app_handle = app.clone();
    let cb: MicrosoftProgressCallback = Arc::new(move |evt: MicrosoftLoginProgressEvent| {
        let _ = app_handle.emit(AUTH_MICROSOFT_PROGRESS_EVENT, &evt);
    });
    state
        .auth_manager
        .complete_microsoft_login(&flow_id, Some(cb))
        .await
}

#[tauri::command]
pub async fn auth_microsoft_cancel_login(
    state: State<'_, LauncherState>,
    flow_id: String,
) -> Result<bool, String> {
    Ok(state.auth_manager.cancel_microsoft_login(&flow_id).await)
}

#[tauri::command]
pub async fn auth_yggdrasil_probe_server(
    state: State<'_, LauncherState>,
    server_url: String,
) -> Result<YggdrasilServerInfo, String> {
    state.auth_manager.probe_yggdrasil_server(&server_url).await
}

#[tauri::command]
pub async fn auth_yggdrasil_remove_server(
    state: State<'_, LauncherState>,
    api_root: String,
) -> Result<Vec<YggdrasilServerInfo>, String> {
    state.auth_manager.remove_yggdrasil_server(&api_root).await
}

#[tauri::command]
pub async fn auth_yggdrasil_login(
    state: State<'_, LauncherState>,
    server_url: String,
    username: String,
    password: String,
) -> Result<YggdrasilLoginResult, String> {
    state
        .auth_manager
        .login_yggdrasil(&server_url, &username, &password)
        .await
}

#[tauri::command]
pub async fn auth_yggdrasil_select_profile(
    state: State<'_, LauncherState>,
    pending_session_id: String,
    profile_id: String,
) -> Result<AccountSummary, String> {
    state
        .auth_manager
        .select_yggdrasil_profile(&pending_session_id, &profile_id)
        .await
}

#[tauri::command]
pub fn auth_get_injector_status(state: State<'_, LauncherState>) -> AuthlibInjectorStatus {
    state.auth_manager.get_authlib_injector_status()
}

#[tauri::command]
pub async fn auth_ensure_injector(
    state: State<'_, LauncherState>,
    force_refresh: Option<bool>,
) -> Result<AuthlibInjectorStatus, String> {
    state
        .auth_manager
        .ensure_authlib_injector(force_refresh.unwrap_or(false))
        .await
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
    app: AppHandle,
    state: State<'_, LauncherState>,
    instance_id: String,
    account_id: Option<String>,
    player_name: Option<String>,
) -> Result<String, String> {
    let profile = {
        let guard = state.instances.lock().await;
        guard
            .iter()
            .find(|item| item.id == instance_id)
            .cloned()
            .ok_or_else(|| format!("Instance '{instance_id}' not found"))?
    };

    let prepared_auth = match state
        .auth_manager
        .prepare_for_launch(account_id.as_deref())
        .await
    {
        Ok(auth) => auth,
        Err(err) => {
            if let Some(name) = player_name.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let added = state.auth_manager.add_offline_account(name, None).await?;
                state
                    .auth_manager
                    .prepare_for_launch(Some(&added.id))
                    .await?
            } else {
                return Err(err);
            }
        }
    };

    let started_at = Instant::now();
    let result = launcher::launch_authenticated_instance(&profile, &prepared_auth).await?;

    let elapsed_secs = started_at.elapsed().as_secs();
    if elapsed_secs > 0 {
        {
            let mut guard = state.instances.lock().await;
            if let Some(item) = guard.iter_mut().find(|item| item.id == instance_id) {
                item.playtime_seconds = item.playtime_seconds.saturating_add(elapsed_secs);
            }
            let _ = state.save_instances_sync(&guard);
        }
        if let Ok(total_secs) = state.add_playtime_seconds(elapsed_secs) {
            let _ = app.emit(PLAYTIME_UPDATED_EVENT, total_secs);
        }
    }

    Ok(result)
}
