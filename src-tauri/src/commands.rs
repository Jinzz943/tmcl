use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, State};

use crate::auth::microsoft::{self, DeviceCodeSession, MicrosoftAuthProgressEvent};
use crate::auth::offline;
use crate::auth::store::prepare_launch_credentials;
use crate::auth::yggdrasil::{
    self, AuthlibInjectorStatus, YggdrasilLoginOutcome, YggdrasilServerInfo,
};
use crate::auth::{AccountKind, AccountListResponse, AccountView};
use crate::java_runtime::{
    example_mirror_rules, DownloadProgressEvent, InstanceJavaOverride, JavaBuildPackage,
    JavaResolveRequest, JavaRuntimeConfig, JavaRuntimeEntry, JavaSelectionRef, MirrorRule,
    ProviderDescriptor, ResolvedJavaResult, VersionMatchResult,
};
use crate::launcher;
use crate::models::{
    CreateInstanceRequest, InstanceProfile, JavaRuntimeInfo, LauncherInfo,
    MinecraftVersionManifest, ModrinthProjectSummary,
};
use crate::state::LauncherState;

const MS_AUTH_PROGRESS_EVENT: &str = "auth://microsoft-progress";
const JAVA_PROGRESS_EVENT: &str = "java-runtime-progress";

#[tauri::command]
pub fn get_launcher_info(state: State<'_, LauncherState>) -> LauncherInfo {
    state.info()
}

#[tauri::command]
pub async fn list_instances(state: State<'_, LauncherState>) -> Result<Vec<InstanceProfile>, String> {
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

// ============================================================================
// Authentication & Account Management Commands
// ============================================================================

#[tauri::command]
pub async fn list_accounts(
    state: State<'_, LauncherState>,
) -> Result<AccountListResponse, String> {
    let guard = state.accounts.lock().await;
    Ok(guard.to_list_response(&state.data_dir))
}

#[tauri::command]
pub async fn set_active_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<AccountView, String> {
    let mut guard = state.accounts.lock().await;
    let active = guard.set_active(&account_id).map_err(String::from)?;
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(active.to_view())
}

#[tauri::command]
pub async fn remove_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<(), String> {
    let mut guard = state.accounts.lock().await;
    guard.remove(&account_id).map_err(String::from)?;
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(())
}

#[tauri::command]
pub fn preview_offline_uuid(username: String) -> String {
    offline::generate_offline_uuid(username.trim())
}

#[tauri::command]
pub async fn create_offline_account(
    state: State<'_, LauncherState>,
    username: String,
    custom_uuid: Option<String>,
) -> Result<AccountView, String> {
    let account =
        offline::create_offline_account(&username, custom_uuid.as_deref()).map_err(String::from)?;
    let mut guard = state.accounts.lock().await;
    let saved = guard.upsert_and_activate(account);
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(saved.to_view())
}

#[tauri::command]
pub async fn start_microsoft_device_login(
    state: State<'_, LauncherState>,
    client_id: Option<String>,
) -> Result<DeviceCodeSession, String> {
    let resolved_client_id = {
        let mut guard = state.accounts.lock().await;
        let resolved =
            microsoft::resolve_client_id(client_id.as_deref(), guard.ms_client_id.as_deref());
        if let Some(custom) = client_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            guard.ms_client_id = Some(custom.to_string());
            let _ = guard.save(&state.data_dir);
        }
        resolved
    };

    microsoft::start_device_code_flow(&state.http_client, &resolved_client_id)
        .await
        .map_err(String::from)
}

#[tauri::command]
pub async fn complete_microsoft_device_login(
    app: AppHandle,
    state: State<'_, LauncherState>,
    client_id: Option<String>,
    device_code: String,
    interval: u64,
    expires_in: u64,
) -> Result<AccountView, String> {
    let resolved_client_id = {
        let guard = state.accounts.lock().await;
        microsoft::resolve_client_id(client_id.as_deref(), guard.ms_client_id.as_deref())
    };

    // Cancel any previously pending device-code poll and register a new cancellation flag.
    let cancel_flag = Arc::new(AtomicBool::new(false));
    {
        let mut cancel_guard = state.ms_login_cancel.lock().await;
        if let Some(prev) = cancel_guard.replace(cancel_flag.clone()) {
            prev.store(true, Ordering::Relaxed);
        }
    }

    let _ = app.emit(
        MS_AUTH_PROGRESS_EVENT,
        &MicrosoftAuthProgressEvent {
            step: 1,
            total_steps: 5,
            title: "Microsoft OAuth 2.0 授权".to_string(),
            detail: "正在等待您在浏览器中完成设备码授权...".to_string(),
            status: "running".to_string(),
        },
    );

    let ms_token_result = microsoft::poll_device_code_token(
        &state.http_client,
        &resolved_client_id,
        &device_code,
        interval,
        expires_in,
        &cancel_flag,
    )
    .await;

    // Clear cancellation slot once polling finishes.
    {
        let mut cancel_guard = state.ms_login_cancel.lock().await;
        if cancel_guard
            .as_ref()
            .is_some_and(|existing| Arc::ptr_eq(existing, &cancel_flag))
        {
            *cancel_guard = None;
        }
    }

    let ms_token = match ms_token_result {
        Ok(token) => {
            let _ = app.emit(
                MS_AUTH_PROGRESS_EVENT,
                &MicrosoftAuthProgressEvent {
                    step: 1,
                    total_steps: 5,
                    title: "Microsoft OAuth 2.0 授权".to_string(),
                    detail: "已获取 Microsoft Access Token 与 Refresh Token".to_string(),
                    status: "done".to_string(),
                },
            );
            token
        }
        Err(err) => {
            let _ = app.emit(
                MS_AUTH_PROGRESS_EVENT,
                &MicrosoftAuthProgressEvent {
                    step: 1,
                    total_steps: 5,
                    title: "Microsoft OAuth 2.0 授权".to_string(),
                    detail: err.to_string(),
                    status: "error".to_string(),
                },
            );
            return Err(err.to_string());
        }
    };

    let account = microsoft::complete_chain_from_ms_token(
        &state.http_client,
        &resolved_client_id,
        ms_token,
        None,
        |event| {
            let _ = app.emit(MS_AUTH_PROGRESS_EVENT, &event);
        },
    )
    .await
    .map_err(|err| {
        let _ = app.emit(
            MS_AUTH_PROGRESS_EVENT,
            &MicrosoftAuthProgressEvent {
                step: 5,
                total_steps: 5,
                title: "认证流程中断".to_string(),
                detail: err.to_string(),
                status: "error".to_string(),
            },
        );
        err.to_string()
    })?;

    let mut guard = state.accounts.lock().await;
    let saved = guard.upsert_and_activate(account);
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(saved.to_view())
}

#[tauri::command]
pub async fn cancel_microsoft_device_login(state: State<'_, LauncherState>) -> Result<(), String> {
    let mut cancel_guard = state.ms_login_cancel.lock().await;
    if let Some(flag) = cancel_guard.take() {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn refresh_account(
    state: State<'_, LauncherState>,
    account_id: String,
) -> Result<AccountView, String> {
    let existing = {
        let guard = state.accounts.lock().await;
        guard
            .find(&account_id)
            .cloned()
            .ok_or_else(|| format!("账户 '{account_id}' 不存在"))?
    };

    let refreshed = match existing.kind {
        AccountKind::Microsoft => {
            microsoft::refresh_microsoft_account(&state.http_client, &existing)
                .await
                .map_err(String::from)?
        }
        AccountKind::AuthlibInjector => {
            yggdrasil::refresh_yggdrasil_account(&state.http_client, &existing)
                .await
                .map_err(String::from)?
        }
        AccountKind::Offline => existing,
    };

    let mut guard = state.accounts.lock().await;
    let saved = guard.upsert_and_activate(refreshed);
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(saved.to_view())
}

#[tauri::command]
pub async fn discover_yggdrasil_server(
    state: State<'_, LauncherState>,
    api_url: String,
) -> Result<YggdrasilServerInfo, String> {
    yggdrasil::discover_yggdrasil_server(&state.http_client, &api_url)
        .await
        .map_err(String::from)
}

#[tauri::command]
pub async fn login_yggdrasil_account(
    state: State<'_, LauncherState>,
    api_url: String,
    username: String,
    password: String,
) -> Result<YggdrasilLoginOutcome, String> {
    let server = yggdrasil::discover_yggdrasil_server(&state.http_client, &api_url)
        .await
        .map_err(String::from)?;

    let auth_result =
        yggdrasil::authenticate_yggdrasil(&state.http_client, &server, &username, &password)
            .await
            .map_err(String::from)?;

    match auth_result {
        Ok(account) => {
            let mut guard = state.accounts.lock().await;
            let saved = guard.upsert_and_activate(account);
            guard.save(&state.data_dir).map_err(String::from)?;
            Ok(YggdrasilLoginOutcome::Authenticated {
                account: saved.to_view(),
            })
        }
        Err((access_token, client_token, profiles)) => Ok(YggdrasilLoginOutcome::SelectProfile {
            api_url: server.api_url,
            server_name: server.server_name,
            prefetched_meta_b64: server.prefetched_meta_b64,
            access_token,
            client_token,
            profiles,
        }),
    }
}

#[tauri::command]
pub async fn select_yggdrasil_profile(
    state: State<'_, LauncherState>,
    api_url: String,
    server_name: String,
    prefetched_meta_b64: String,
    access_token: String,
    client_token: String,
    profile_id: String,
    profile_name: String,
) -> Result<AccountView, String> {
    let server = YggdrasilServerInfo {
        api_url,
        server_name,
        implementation_name: None,
        implementation_version: None,
        homepage: None,
        register_url: None,
        skin_domains: Vec::new(),
        prefetched_meta_b64,
    };

    let account = yggdrasil::select_and_bind_profile(
        &state.http_client,
        &server,
        &access_token,
        &client_token,
        &profile_id,
        &profile_name,
    )
    .await
    .map_err(String::from)?;

    let mut guard = state.accounts.lock().await;
    let saved = guard.upsert_and_activate(account);
    guard.save(&state.data_dir).map_err(String::from)?;
    Ok(saved.to_view())
}

#[tauri::command]
pub async fn ensure_authlib_injector(
    state: State<'_, LauncherState>,
    force_update: Option<bool>,
) -> Result<AuthlibInjectorStatus, String> {
    yggdrasil::ensure_authlib_injector_jar(
        &state.http_client,
        &state.data_dir,
        force_update.unwrap_or(false),
    )
    .await
    .map_err(String::from)
}

#[tauri::command]
pub async fn launch_instance(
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

    // Resolve account from store; fallback to quick offline account if legacy `player_name` was passed.
    let selected_account = {
        let guard = state.accounts.lock().await;
        guard.resolve_account(account_id.as_deref()).cloned()
    };

    let account = match selected_account {
        Some(acc) => acc,
        None => {
            let fallback_name = player_name
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "请先在「账户管理」中添加并选择一个账户再启动游戏".to_string())?;
            offline::create_offline_account(fallback_name, None).map_err(String::from)?
        }
    };

    let (refreshed_account, credentials) =
        prepare_launch_credentials(&state.http_client, &state.data_dir, &account)
            .await
            .map_err(String::from)?;

    // Persist refreshed token / last_used_at timestamp if the account exists in the store.
    {
        let mut guard = state.accounts.lock().await;
        if guard.find(&refreshed_account.id).is_some() {
            guard.upsert_and_activate(refreshed_account);
            let _ = guard.save(&state.data_dir);
        }
    }

    launcher::launch_instance_with_auth(&profile, &credentials).await
}
