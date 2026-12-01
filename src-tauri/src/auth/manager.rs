use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use lighty_launcher::auth::{AuthProvider, SecretString, UserProfile};
use sha2::{Digest, Sha256};
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::auth::injector::{ensure_authlib_injector, inspect_local_injector};
use crate::auth::microsoft::{
    exchange_microsoft_token_to_minecraft, poll_device_code_token, refresh_microsoft_session,
    request_device_code, validate_client_id, MicrosoftAuthOutcome, MicrosoftEndpoints,
    PollTokenError,
};
use crate::auth::offline::{resolve_offline_uuid, validate_offline_username};
use crate::auth::store::{
    load_accounts_store, load_auth_config, reconcile_active_account, save_accounts_store,
    save_auth_config,
};
use crate::auth::types::{
    now_unix_secs, AccountSummary, AccountType, AccountsSnapshot, AccountsStoreData, AuthConfig,
    AuthlibInjectorStatus, MicrosoftDeviceCodeStart, MicrosoftLoginProgressEvent,
    MicrosoftLoginStage, PreparedLaunchAuth, StoredAccount, YggdrasilLoginResult,
    YggdrasilProfileOption, YggdrasilServerInfo,
};
use crate::auth::yggdrasil::{
    self, fetch_profile_textures, probe_yggdrasil_server, YggdrasilProfile,
};

pub type MicrosoftProgressCallback = Arc<dyn Fn(MicrosoftLoginProgressEvent) + Send + Sync>;

struct ActiveMicrosoftFlow {
    client_id: String,
    device_code: String,
    user_code: String,
    verification_uri: String,
    interval: u64,
    expires_in: u64,
    created_at: Instant,
    cancel_flag: Arc<AtomicBool>,
}

struct PendingYggdrasilSession {
    server: YggdrasilServerInfo,
    login_account: String,
    access_token: String,
    client_token: String,
    profiles: Vec<YggdrasilProfile>,
    created_at: Instant,
}

struct AuthStoreGuard {
    store: AccountsStoreData,
    config: AuthConfig,
}

pub struct AuthManager {
    data_dir: PathBuf,
    http_client: reqwest::Client,
    microsoft_endpoints: MicrosoftEndpoints,
    inner: Mutex<AuthStoreGuard>,
    active_ms_flows: Mutex<HashMap<String, ActiveMicrosoftFlow>>,
    pending_yggdrasil: Mutex<HashMap<String, PendingYggdrasilSession>>,
}

impl AuthManager {
    pub fn new(data_dir: PathBuf, http_client: reqwest::Client) -> Self {
        Self::with_endpoints(data_dir, http_client, MicrosoftEndpoints::default())
    }

    pub fn with_endpoints(
        data_dir: PathBuf,
        http_client: reqwest::Client,
        microsoft_endpoints: MicrosoftEndpoints,
    ) -> Self {
        let store = load_accounts_store(&data_dir);
        let config = load_auth_config(&data_dir);

        Self {
            data_dir,
            http_client,
            microsoft_endpoints,
            inner: Mutex::new(AuthStoreGuard { store, config }),
            active_ms_flows: Mutex::new(HashMap::new()),
            pending_yggdrasil: Mutex::new(HashMap::new()),
        }
    }

    pub async fn get_snapshot(&self) -> AccountsSnapshot {
        let guard = self.inner.lock().await;
        build_snapshot(&guard.store, &guard.config)
    }

    pub async fn get_auth_config(&self) -> AuthConfig {
        let guard = self.inner.lock().await;
        guard.config.clone()
    }

    pub async fn update_auth_config(&self, mut config: AuthConfig) -> Result<AuthConfig, String> {
        config.microsoft_client_id = config.microsoft_client_id.trim().to_string();
        if config
            .microsoft_client_id
            .chars()
            .any(char::is_whitespace)
        {
            return Err("Azure App Client ID 不能包含空格或换行符".to_string());
        }
        let mut guard = self.inner.lock().await;
        save_auth_config(&self.data_dir, &config)?;
        guard.config = config.clone();
        Ok(config)
    }

    // =========================================================================
    // 1. 离线登录（Offline）
    // =========================================================================

    pub async fn add_offline_account(
        &self,
        username: &str,
        custom_uuid: Option<&str>,
    ) -> Result<AccountSummary, String> {
        let valid_name = validate_offline_username(username)?;
        let (uuid, is_custom_uuid) = resolve_offline_uuid(&valid_name, custom_uuid)?;
        let now = now_unix_secs();

        let mut guard = self.inner.lock().await;
        if let Some(existing) = guard.store.accounts.iter_mut().find(|acc| {
            acc.account_type == AccountType::Offline
                && (acc.uuid.eq_ignore_ascii_case(&uuid)
                    || acc.username.eq_ignore_ascii_case(&valid_name))
        }) {
            existing.username = valid_name;
            existing.uuid = uuid;
            existing.custom_uuid = is_custom_uuid;
            existing.last_used_at = now;
            existing.needs_reauth = false;
            let active_id = existing.id.clone();
            let summary = existing.to_summary(Some(&active_id));
            guard.store.active_account_id = Some(active_id);
            save_accounts_store(&self.data_dir, &guard.store)?;
            return Ok(summary);
        }

        let id = format!("offline:{}", Uuid::new_v4().simple());
        let record = StoredAccount {
            id: id.clone(),
            account_type: AccountType::Offline,
            username: valid_name,
            uuid,
            skin_url: None,
            skin_model: Some("classic".to_string()),
            cape_url: None,
            access_token: None,
            refresh_token: None,
            client_token: None,
            expires_at: None,
            client_id: None,
            xuid: None,
            yggdrasil_server_url: None,
            yggdrasil_server_name: None,
            yggdrasil_homepage: None,
            yggdrasil_register: None,
            yggdrasil_login_account: None,
            yggdrasil_prefetched_metadata: None,
            custom_uuid: is_custom_uuid,
            created_at: now,
            last_used_at: now,
            needs_reauth: false,
        };

        let summary = record.to_summary(Some(&id));
        guard.store.accounts.push(record);
        guard.store.active_account_id = Some(id);
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(summary)
    }

    pub async fn update_offline_account(
        &self,
        account_id: &str,
        username: &str,
        custom_uuid: Option<&str>,
    ) -> Result<AccountSummary, String> {
        let valid_name = validate_offline_username(username)?;
        let (uuid, is_custom_uuid) = resolve_offline_uuid(&valid_name, custom_uuid)?;
        let now = now_unix_secs();

        let mut guard = self.inner.lock().await;
        let active_id = guard.store.active_account_id.clone();
        let target = guard
            .store
            .accounts
            .iter_mut()
            .find(|acc| acc.id == account_id)
            .ok_or_else(|| "未找到指定的离线账号".to_string())?;

        if target.account_type != AccountType::Offline {
            return Err("仅支持编辑离线模式角色的名称与 UUID".to_string());
        }

        target.username = valid_name;
        target.uuid = uuid;
        target.custom_uuid = is_custom_uuid;
        target.last_used_at = now;
        let summary = target.to_summary(active_id.as_deref());
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(summary)
    }

    // =========================================================================
    // 2. 微软正版登录（Microsoft OAuth 2.0 Device Code Flow）
    // =========================================================================

    pub async fn start_microsoft_login(
        &self,
        client_id_override: Option<String>,
    ) -> Result<MicrosoftDeviceCodeStart, String> {
        let client_id = {
            let mut guard = self.inner.lock().await;
            let raw = match client_id_override {
                Some(ref s) if !s.trim().is_empty() => s.trim().to_string(),
                _ => guard.config.microsoft_client_id.clone(),
            };
            let validated = validate_client_id(&raw)?;
            if guard.config.microsoft_client_id != validated {
                guard.config.microsoft_client_id = validated.clone();
                let _ = save_auth_config(&self.data_dir, &guard.config);
            }
            validated
        };

        let grant =
            request_device_code(&self.http_client, &self.microsoft_endpoints, &client_id).await?;
        let flow_id = format!("msa-flow-{}", Uuid::new_v4().simple());

        let start = MicrosoftDeviceCodeStart {
            flow_id: flow_id.clone(),
            user_code: grant.user_code.clone(),
            verification_uri: grant.verification_uri.clone(),
            expires_in: grant.expires_in,
            interval: grant.interval,
            message: grant.message,
        };

        let mut flows = self.active_ms_flows.lock().await;
        // 清理过期流程
        flows.retain(|_, f| f.created_at.elapsed() < Duration::from_secs(f.expires_in + 60));
        flows.insert(
            flow_id,
            ActiveMicrosoftFlow {
                client_id,
                device_code: grant.device_code,
                user_code: grant.user_code,
                verification_uri: grant.verification_uri,
                interval: grant.interval,
                expires_in: grant.expires_in,
                created_at: Instant::now(),
                cancel_flag: Arc::new(AtomicBool::new(false)),
            },
        );

        Ok(start)
    }

    pub async fn complete_microsoft_login(
        &self,
        flow_id: &str,
        progress_cb: Option<MicrosoftProgressCallback>,
    ) -> Result<AccountSummary, String> {
        let (client_id, device_code, user_code, verification_uri, interval, expires_in, cancel_flag) = {
            let flows = self.active_ms_flows.lock().await;
            let flow = flows
                .get(flow_id)
                .ok_or_else(|| "微软登录会话不存在或已过期，请重新发起登录".to_string())?;
            (
                flow.client_id.clone(),
                flow.device_code.clone(),
                flow.user_code.clone(),
                flow.verification_uri.clone(),
                flow.interval,
                flow.expires_in,
                Arc::clone(&flow.cancel_flag),
            )
        };

        let emit = |stage: MicrosoftLoginStage,
                    message: &str,
                    account: Option<AccountSummary>,
                    error: Option<String>| {
            if let Some(cb) = &progress_cb {
                cb(MicrosoftLoginProgressEvent {
                    flow_id: flow_id.to_string(),
                    stage,
                    message: message.to_string(),
                    user_code: Some(user_code.clone()),
                    verification_uri: Some(verification_uri.clone()),
                    account,
                    error,
                });
            }
        };

        emit(
            MicrosoftLoginStage::Polling,
            "等待你在浏览器中完成微软账号授权...",
            None,
            None,
        );

        let poll_result = poll_device_code_token(
            &self.http_client,
            &self.microsoft_endpoints,
            &client_id,
            &device_code,
            interval,
            expires_in,
            cancel_flag,
        )
        .await;

        let ms_token = match poll_result {
            Ok(token) => token,
            Err(PollTokenError::Cancelled) => {
                self.active_ms_flows.lock().await.remove(flow_id);
                let msg = PollTokenError::Cancelled.into_message();
                emit(MicrosoftLoginStage::Cancelled, &msg, None, Some(msg.clone()));
                return Err(msg);
            }
            Err(err) => {
                self.active_ms_flows.lock().await.remove(flow_id);
                let msg = err.into_message();
                emit(MicrosoftLoginStage::Failed, &msg, None, Some(msg.clone()));
                return Err(msg);
            }
        };

        let exchange_result = exchange_microsoft_token_to_minecraft(
            &self.http_client,
            &self.microsoft_endpoints,
            ms_token,
            |stage, msg| emit(stage, msg, None, None),
        )
        .await;

        self.active_ms_flows.lock().await.remove(flow_id);

        let outcome = match exchange_result {
            Ok(data) => data,
            Err(err) => {
                emit(MicrosoftLoginStage::Failed, &err, None, Some(err.clone()));
                return Err(err);
            }
        };

        let summary = self.upsert_microsoft_account(&client_id, outcome).await?;
        emit(
            MicrosoftLoginStage::Completed,
            &format!("欢迎回来，{}", summary.username),
            Some(summary.clone()),
            None,
        );
        Ok(summary)
    }

    pub async fn cancel_microsoft_login(&self, flow_id: &str) -> bool {
        let flows = self.active_ms_flows.lock().await;
        if let Some(flow) = flows.get(flow_id) {
            flow.cancel_flag.store(true, Ordering::Relaxed);
            true
        } else {
            false
        }
    }

    async fn upsert_microsoft_account(
        &self,
        client_id: &str,
        outcome: MicrosoftAuthOutcome,
    ) -> Result<AccountSummary, String> {
        let now = now_unix_secs();
        let id = format!("msa:{}", outcome.uuid);

        let mut guard = self.inner.lock().await;
        if let Some(existing) = guard.store.accounts.iter_mut().find(|acc| acc.id == id) {
            existing.username = outcome.username;
            existing.uuid = outcome.uuid;
            existing.skin_url = outcome.skin_url;
            existing.skin_model = outcome.skin_model;
            existing.cape_url = outcome.cape_url;
            existing.access_token = Some(outcome.mc_access_token);
            if outcome.ms_refresh_token.is_some() {
                existing.refresh_token = outcome.ms_refresh_token;
            }
            existing.expires_at = Some(outcome.expires_at);
            existing.client_id = Some(client_id.to_string());
            existing.xuid = outcome.xuid;
            existing.last_used_at = now;
            existing.needs_reauth = false;
            let summary = existing.to_summary(Some(&id));
            guard.store.active_account_id = Some(id);
            save_accounts_store(&self.data_dir, &guard.store)?;
            return Ok(summary);
        }

        let record = StoredAccount {
            id: id.clone(),
            account_type: AccountType::Microsoft,
            username: outcome.username,
            uuid: outcome.uuid,
            skin_url: outcome.skin_url,
            skin_model: outcome.skin_model,
            cape_url: outcome.cape_url,
            access_token: Some(outcome.mc_access_token),
            refresh_token: outcome.ms_refresh_token,
            client_token: None,
            expires_at: Some(outcome.expires_at),
            client_id: Some(client_id.to_string()),
            xuid: outcome.xuid,
            yggdrasil_server_url: None,
            yggdrasil_server_name: None,
            yggdrasil_homepage: None,
            yggdrasil_register: None,
            yggdrasil_login_account: None,
            yggdrasil_prefetched_metadata: None,
            custom_uuid: false,
            created_at: now,
            last_used_at: now,
            needs_reauth: false,
        };
        let summary = record.to_summary(Some(&id));
        guard.store.accounts.push(record);
        guard.store.active_account_id = Some(id);
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(summary)
    }

    // =========================================================================
    // 3. 第三方皮肤站登录（Authlib-Injector / Yggdrasil）
    // =========================================================================

    pub async fn probe_yggdrasil_server(
        &self,
        raw_url: &str,
    ) -> Result<YggdrasilServerInfo, String> {
        let info = probe_yggdrasil_server(&self.http_client, raw_url).await?;
        let mut guard = self.inner.lock().await;
        upsert_yggdrasil_server_in_store(&mut guard.store, info.clone());
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(info)
    }

    pub async fn remove_yggdrasil_server(
        &self,
        api_root: &str,
    ) -> Result<Vec<YggdrasilServerInfo>, String> {
        let normalized = api_root.trim().trim_end_matches('/');
        let mut guard = self.inner.lock().await;
        guard
            .store
            .yggdrasil_servers
            .retain(|s| s.api_root.trim_end_matches('/') != normalized);
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(guard.store.yggdrasil_servers.clone())
    }

    pub async fn login_yggdrasil(
        &self,
        server_url: &str,
        username: &str,
        password: &str,
    ) -> Result<YggdrasilLoginResult, String> {
        let login_account = username.trim();
        if login_account.is_empty() {
            return Err("请输入皮肤站登录邮箱或用户名".to_string());
        }
        if password.is_empty() {
            return Err("请输入皮肤站登录密码".to_string());
        }

        // 总是实时探测一次以通过 ALI 解析出最新 API 根地址与最新预取元数据
        let server_info = self.probe_yggdrasil_server(server_url).await?;
        let client_token = Uuid::new_v4().simple().to_string();

        let auth_out = yggdrasil::authenticate(
            &self.http_client,
            &server_info.api_root,
            login_account,
            password,
            &client_token,
        )
        .await?;

        if let Some(profile) = auth_out.selected_profile {
            let summary = self
                .finalize_yggdrasil_account(
                    &server_info,
                    login_account,
                    &auth_out.access_token,
                    &auth_out.client_token,
                    &profile,
                )
                .await?;
            return Ok(YggdrasilLoginResult::Authenticated { account: summary });
        }

        if auth_out.available_profiles.is_empty() {
            return Err(
                "该皮肤站账号下尚未创建任何游戏角色，请先前往皮肤站网页端创建角色后再登录"
                    .to_string(),
            );
        }

        // 若只有一个可用角色，按规范自动调用 refresh 绑定该角色，省去多余一步点击
        if auth_out.available_profiles.len() == 1 {
            let only = &auth_out.available_profiles[0];
            let refreshed = yggdrasil::refresh(
                &self.http_client,
                &server_info.api_root,
                &auth_out.access_token,
                &auth_out.client_token,
                Some((&only.id, &only.name)),
            )
            .await?;

            let bound_profile = refreshed.selected_profile.unwrap_or_else(|| only.clone());
            let summary = self
                .finalize_yggdrasil_account(
                    &server_info,
                    login_account,
                    &refreshed.access_token,
                    &refreshed.client_token,
                    &bound_profile,
                )
                .await?;
            return Ok(YggdrasilLoginResult::Authenticated { account: summary });
        }

        // 多个可用角色：缓存未绑定会话（令牌不暴露给前端），返回角色候选列表供用户选择
        let mut options = Vec::with_capacity(auth_out.available_profiles.len());
        for profile in &auth_out.available_profiles {
            let textures =
                fetch_profile_textures(&self.http_client, &server_info.api_root, &profile.id).await;
            options.push(YggdrasilProfileOption {
                id: profile.id.clone(),
                name: profile.name.clone(),
                skin_url: textures.skin_url,
                skin_model: textures.skin_model,
            });
        }

        let pending_session_id = format!("ygg-pending-{}", Uuid::new_v4().simple());
        {
            let mut pending = self.pending_yggdrasil.lock().await;
            pending.retain(|_, s| s.created_at.elapsed() < Duration::from_secs(600));
            pending.insert(
                pending_session_id.clone(),
                PendingYggdrasilSession {
                    server: server_info.clone(),
                    login_account: login_account.to_string(),
                    access_token: auth_out.access_token,
                    client_token: auth_out.client_token,
                    profiles: auth_out.available_profiles,
                    created_at: Instant::now(),
                },
            );
        }

        Ok(YggdrasilLoginResult::SelectProfile {
            pending_session_id,
            server_name: server_info.server_name,
            api_root: server_info.api_root,
            profiles: options,
        })
    }

    pub async fn select_yggdrasil_profile(
        &self,
        pending_session_id: &str,
        profile_id: &str,
    ) -> Result<AccountSummary, String> {
        let session = {
            let mut pending = self.pending_yggdrasil.lock().await;
            pending
                .remove(pending_session_id)
                .ok_or_else(|| "角色选择会话已过期，请重新登录皮肤站".to_string())?
        };

        let chosen = session
            .profiles
            .iter()
            .find(|p| p.id.eq_ignore_ascii_case(profile_id))
            .ok_or_else(|| "所选游戏角色不存在于当前皮肤站账号中".to_string())?;

        let refreshed = yggdrasil::refresh(
            &self.http_client,
            &session.server.api_root,
            &session.access_token,
            &session.client_token,
            Some((&chosen.id, &chosen.name)),
        )
        .await?;

        let bound_profile = refreshed.selected_profile.unwrap_or_else(|| chosen.clone());
        self.finalize_yggdrasil_account(
            &session.server,
            &session.login_account,
            &refreshed.access_token,
            &refreshed.client_token,
            &bound_profile,
        )
        .await
    }

    async fn finalize_yggdrasil_account(
        &self,
        server: &YggdrasilServerInfo,
        login_account: &str,
        access_token: &str,
        client_token: &str,
        profile: &YggdrasilProfile,
    ) -> Result<AccountSummary, String> {
        let textures =
            fetch_profile_textures(&self.http_client, &server.api_root, &profile.id).await;
        let now = now_unix_secs();
        let id = format!(
            "yggdrasil:{}:{}",
            short_hash(&server.api_root),
            profile.id
        );

        let mut guard = self.inner.lock().await;
        upsert_yggdrasil_server_in_store(&mut guard.store, server.clone());

        if let Some(existing) = guard.store.accounts.iter_mut().find(|acc| acc.id == id) {
            existing.username = profile.name.clone();
            existing.uuid = profile.id.clone();
            existing.skin_url = textures.skin_url;
            existing.skin_model = textures.skin_model;
            existing.cape_url = textures.cape_url;
            existing.access_token = Some(access_token.to_string());
            existing.client_token = Some(client_token.to_string());
            existing.yggdrasil_server_url = Some(server.api_root.clone());
            existing.yggdrasil_server_name = Some(server.server_name.clone());
            existing.yggdrasil_homepage = server.homepage.clone();
            existing.yggdrasil_register = server.register.clone();
            existing.yggdrasil_login_account = Some(login_account.to_string());
            existing.yggdrasil_prefetched_metadata = Some(server.prefetched_base64.clone());
            existing.last_used_at = now;
            existing.needs_reauth = false;
            let summary = existing.to_summary(Some(&id));
            guard.store.active_account_id = Some(id);
            save_accounts_store(&self.data_dir, &guard.store)?;
            return Ok(summary);
        }

        let record = StoredAccount {
            id: id.clone(),
            account_type: AccountType::AuthlibInjector,
            username: profile.name.clone(),
            uuid: profile.id.clone(),
            skin_url: textures.skin_url,
            skin_model: textures.skin_model,
            cape_url: textures.cape_url,
            access_token: Some(access_token.to_string()),
            refresh_token: None,
            client_token: Some(client_token.to_string()),
            expires_at: None,
            client_id: None,
            xuid: None,
            yggdrasil_server_url: Some(server.api_root.clone()),
            yggdrasil_server_name: Some(server.server_name.clone()),
            yggdrasil_homepage: server.homepage.clone(),
            yggdrasil_register: server.register.clone(),
            yggdrasil_login_account: Some(login_account.to_string()),
            yggdrasil_prefetched_metadata: Some(server.prefetched_base64.clone()),
            custom_uuid: false,
            created_at: now,
            last_used_at: now,
            needs_reauth: false,
        };

        let summary = record.to_summary(Some(&id));
        guard.store.accounts.push(record);
        guard.store.active_account_id = Some(id);
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(summary)
    }

    // =========================================================================
    // 4. 通用账号操作（切换、删除、刷新、Authlib-Injector 状态）
    // =========================================================================

    pub async fn set_active_account(&self, account_id: &str) -> Result<AccountsSnapshot, String> {
        let mut guard = self.inner.lock().await;
        let exists = guard
            .store
            .accounts
            .iter_mut()
            .find(|acc| acc.id == account_id);

        let Some(target) = exists else {
            return Err(format!("账号 '{account_id}' 不存在"));
        };
        target.last_used_at = now_unix_secs();
        guard.store.active_account_id = Some(account_id.to_string());
        save_accounts_store(&self.data_dir, &guard.store)?;
        Ok(build_snapshot(&guard.store, &guard.config))
    }

    pub async fn remove_account(&self, account_id: &str) -> Result<AccountsSnapshot, String> {
        let removed_ygg = {
            let mut guard = self.inner.lock().await;
            let pos = guard
                .store
                .accounts
                .iter()
                .position(|acc| acc.id == account_id)
                .ok_or_else(|| format!("账号 '{account_id}' 不存在"))?;
            let removed = guard.store.accounts.remove(pos);
            reconcile_active_account(&mut guard.store);
            save_accounts_store(&self.data_dir, &guard.store)?;

            if removed.account_type == AccountType::AuthlibInjector {
                match (
                    removed.yggdrasil_server_url,
                    removed.access_token,
                    removed.client_token,
                ) {
                    (Some(api_root), Some(at), Some(ct)) => Some((api_root, at, ct)),
                    _ => None,
                }
            } else {
                None
            }
        };

        // 移除皮肤站账号时尽力吊销远端令牌，不阻塞主流程
        if let Some((api_root, at, ct)) = removed_ygg {
            let _ = yggdrasil::invalidate(&self.http_client, &api_root, &at, &ct).await;
        }

        Ok(self.get_snapshot().await)
    }

    pub async fn refresh_account(&self, account_id: &str) -> Result<AccountSummary, String> {
        let (account, fallback_client_id) = {
            let guard = self.inner.lock().await;
            let acc = guard
                .store
                .accounts
                .iter()
                .find(|a| a.id == account_id)
                .cloned()
                .ok_or_else(|| format!("账号 '{account_id}' 不存在"))?;
            (acc, guard.config.microsoft_client_id.clone())
        };

        match account.account_type {
            AccountType::Offline => {
                let guard = self.inner.lock().await;
                Ok(account.to_summary(guard.store.active_account_id.as_deref()))
            }
            AccountType::Microsoft => {
                let refresh_token = account
                    .refresh_token
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "该微软账号缺少刷新令牌，请重新登录".to_string())?;
                let client_id = account
                    .client_id
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or(&fallback_client_id);
                let client_id = validate_client_id(client_id)?;

                match refresh_microsoft_session(
                    &self.http_client,
                    &self.microsoft_endpoints,
                    &client_id,
                    refresh_token,
                    |_, _| {},
                )
                .await
                {
                    Ok(outcome) => self.upsert_microsoft_account(&client_id, outcome).await,
                    Err(err) => {
                        self.mark_needs_reauth(account_id, true).await;
                        Err(err)
                    }
                }
            }
            AccountType::AuthlibInjector => {
                let api_root = account
                    .yggdrasil_server_url
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少 API 地址，请重新登录".to_string())?;
                let access_token = account
                    .access_token
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少访问令牌，请重新登录".to_string())?;
                let client_token = account
                    .client_token
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少客户端令牌，请重新登录".to_string())?;

                // 同步最新的服务器预取元数据（失败时沿用已缓存值）
                let fresh_server = probe_yggdrasil_server(&self.http_client, api_root).await.ok();

                let refreshed = match yggdrasil::refresh(
                    &self.http_client,
                    api_root,
                    access_token,
                    client_token,
                    None,
                )
                .await
                {
                    Ok(r) => r,
                    Err(err) => {
                        self.mark_needs_reauth(account_id, true).await;
                        return Err(err);
                    }
                };

                let next_uuid = refreshed
                    .selected_profile
                    .as_ref()
                    .map(|p| p.id.clone())
                    .unwrap_or_else(|| account.uuid.clone());
                let next_name = refreshed
                    .selected_profile
                    .as_ref()
                    .map(|p| p.name.clone())
                    .unwrap_or_else(|| account.username.clone());

                let textures =
                    fetch_profile_textures(&self.http_client, api_root, &next_uuid).await;
                let now = now_unix_secs();

                let mut guard = self.inner.lock().await;
                if let Some(ref srv) = fresh_server {
                    upsert_yggdrasil_server_in_store(&mut guard.store, srv.clone());
                }
                let active_id = guard.store.active_account_id.clone();
                let target = guard
                    .store
                    .accounts
                    .iter_mut()
                    .find(|a| a.id == account_id)
                    .ok_or_else(|| "账号已被移除".to_string())?;

                target.username = next_name;
                target.uuid = next_uuid;
                target.access_token = Some(refreshed.access_token);
                target.client_token = Some(refreshed.client_token);
                if textures.skin_url.is_some() {
                    target.skin_url = textures.skin_url;
                    target.skin_model = textures.skin_model;
                }
                if textures.cape_url.is_some() {
                    target.cape_url = textures.cape_url;
                }
                if let Some(ref srv) = fresh_server {
                    target.yggdrasil_server_name = Some(srv.server_name.clone());
                    target.yggdrasil_homepage = srv.homepage.clone();
                    target.yggdrasil_register = srv.register.clone();
                    target.yggdrasil_prefetched_metadata = Some(srv.prefetched_base64.clone());
                }
                target.last_used_at = now;
                target.needs_reauth = false;

                let summary = target.to_summary(active_id.as_deref());
                save_accounts_store(&self.data_dir, &guard.store)?;
                Ok(summary)
            }
        }
    }

    pub fn get_authlib_injector_status(&self) -> AuthlibInjectorStatus {
        inspect_local_injector(&self.data_dir)
    }

    pub async fn ensure_authlib_injector(
        &self,
        force_refresh: bool,
    ) -> Result<AuthlibInjectorStatus, String> {
        let prefer_mirror = {
            let guard = self.inner.lock().await;
            guard.config.authlib_injector_mirror_enabled
        };
        ensure_authlib_injector(
            &self.http_client,
            &self.data_dir,
            prefer_mirror,
            force_refresh,
        )
        .await
    }

    // =========================================================================
    // 5. 启动前认证准备（自动刷新令牌 + 准备 authlib-injector JVM 参数）
    // =========================================================================

    pub async fn prepare_for_launch(
        &self,
        account_id: Option<&str>,
    ) -> Result<PreparedLaunchAuth, String> {
        let target = {
            let guard = self.inner.lock().await;
            let resolved_id = account_id.or(guard.store.active_account_id.as_deref());
            match resolved_id {
                Some(id) => guard
                    .store
                    .accounts
                    .iter()
                    .find(|acc| acc.id == id)
                    .cloned()
                    .ok_or_else(|| "所选登录账号不存在，请重新选择账号".to_string())?,
                None => {
                    return Err("尚未选择任何玩家账号，请先在「账号管理」中添加或登录账号".to_string())
                }
            }
        };

        match target.account_type {
            AccountType::Offline => {
                let user_profile = UserProfile::offline(target.username.clone(), target.uuid.clone());
                let summary = {
                    let guard = self.inner.lock().await;
                    target.to_summary(guard.store.active_account_id.as_deref())
                };
                Ok(PreparedLaunchAuth {
                    account: summary,
                    user_profile,
                    user_type_override: None,
                    jvm_options: Vec::new(),
                })
            }
            AccountType::Microsoft => {
                let now = now_unix_secs();
                let needs_refresh = target.needs_reauth
                    || target.access_token.as_deref().unwrap_or("").is_empty()
                    || target.expires_at.is_none_or(|exp| exp <= now.saturating_add(300));

                if needs_refresh {
                    self.refresh_account(&target.id).await?;
                }

                let refreshed_acc = self.get_stored_account(&target.id).await?;
                let access_token = refreshed_acc
                    .access_token
                    .clone()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "微软正版访问令牌缺失，请重新登录".to_string())?;
                let client_id = refreshed_acc.client_id.clone().unwrap_or_default();

                let user_profile = UserProfile {
                    id: None,
                    username: refreshed_acc.username.clone(),
                    uuid: refreshed_acc.uuid.clone(),
                    access_token: Some(SecretString::from(access_token)),
                    xuid: refreshed_acc.xuid.clone(),
                    email: None,
                    email_verified: true,
                    money: None,
                    role: None,
                    banned: false,
                    provider: AuthProvider::Microsoft {
                        client_id,
                        refresh_token: refreshed_acc
                            .refresh_token
                            .clone()
                            .map(SecretString::from),
                    },
                };

                let summary = {
                    let guard = self.inner.lock().await;
                    refreshed_acc.to_summary(guard.store.active_account_id.as_deref())
                };
                Ok(PreparedLaunchAuth {
                    account: summary,
                    user_profile,
                    user_type_override: None,
                    jvm_options: Vec::new(),
                })
            }
            AccountType::AuthlibInjector => {
                let api_root = target
                    .yggdrasil_server_url
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少 API 地址，请重新登录".to_string())?;
                let access_token = target
                    .access_token
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少访问令牌，请重新登录".to_string())?;
                let client_token = target
                    .client_token
                    .as_deref()
                    .ok_or_else(|| "皮肤站账号缺少客户端令牌，请重新登录".to_string())?;

                // 先校验令牌是否依然有效，无效则尝试自动 refresh
                let valid = if target.needs_reauth {
                    false
                } else {
                    yggdrasil::validate(&self.http_client, api_root, access_token, client_token)
                        .await
                        .unwrap_or(false)
                };

                if !valid {
                    self.refresh_account(&target.id).await?;
                }

                let fresh_acc = self.get_stored_account(&target.id).await?;
                let fresh_api_root = fresh_acc
                    .yggdrasil_server_url
                    .clone()
                    .ok_or_else(|| "皮肤站 API 地址缺失".to_string())?;
                let fresh_access_token = fresh_acc
                    .access_token
                    .clone()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| "皮肤站访问令牌缺失，请重新登录".to_string())?;

                // 确保预取元数据存在
                let prefetched_base64 = match fresh_acc.yggdrasil_prefetched_metadata.clone() {
                    Some(b64) if !b64.is_empty() => b64,
                    _ => {
                        let srv = probe_yggdrasil_server(&self.http_client, &fresh_api_root).await?;
                        srv.prefetched_base64
                    }
                };

                // 确保 authlib-injector.jar 已就绪并通过 SHA-256 校验
                let injector_status = self.ensure_authlib_injector(false).await?;
                let jar_path = injector_status
                    .jar_path
                    .ok_or_else(|| "未能定位本地 authlib-injector.jar".to_string())?;

                let user_profile = UserProfile {
                    id: None,
                    username: fresh_acc.username.clone(),
                    uuid: fresh_acc.uuid.clone(),
                    access_token: Some(SecretString::from(fresh_access_token)),
                    xuid: None,
                    email: fresh_acc.yggdrasil_login_account.clone(),
                    email_verified: true,
                    money: None,
                    role: None,
                    banned: false,
                    provider: AuthProvider::Custom {
                        base_url: fresh_api_root.clone(),
                    },
                };

                let jvm_options = vec![
                    (format!("javaagent:{jar_path}={fresh_api_root}"), String::new()),
                    (
                        "Dauthlibinjector.yggdrasil.prefetched".to_string(),
                        prefetched_base64,
                    ),
                    ("Dauthlibinjector.side".to_string(), "client".to_string()),
                ];

                let summary = {
                    let guard = self.inner.lock().await;
                    fresh_acc.to_summary(guard.store.active_account_id.as_deref())
                };
                Ok(PreparedLaunchAuth {
                    account: summary,
                    user_profile,
                    user_type_override: Some("mojang".to_string()),
                    jvm_options,
                })
            }
        }
    }

    async fn get_stored_account(&self, account_id: &str) -> Result<StoredAccount, String> {
        let guard = self.inner.lock().await;
        guard
            .store
            .accounts
            .iter()
            .find(|a| a.id == account_id)
            .cloned()
            .ok_or_else(|| format!("账号 '{account_id}' 不存在"))
    }

    async fn mark_needs_reauth(&self, account_id: &str, value: bool) {
        let mut guard = self.inner.lock().await;
        if let Some(acc) = guard
            .store
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
        {
            acc.needs_reauth = value;
            let _ = save_accounts_store(&self.data_dir, &guard.store);
        }
    }
}

fn build_snapshot(store: &AccountsStoreData, config: &AuthConfig) -> AccountsSnapshot {
    let active_id = store.active_account_id.as_deref();
    let accounts = store
        .accounts
        .iter()
        .map(|acc| acc.to_summary(active_id))
        .collect();
    AccountsSnapshot {
        accounts,
        active_account_id: store.active_account_id.clone(),
        auth_config: config.clone(),
        yggdrasil_servers: store.yggdrasil_servers.clone(),
    }
}

fn upsert_yggdrasil_server_in_store(store: &mut AccountsStoreData, info: YggdrasilServerInfo) {
    if let Some(existing) = store
        .yggdrasil_servers
        .iter_mut()
        .find(|s| s.api_root.eq_ignore_ascii_case(&info.api_root))
    {
        *existing = info;
    } else {
        store.yggdrasil_servers.push(info);
    }
}

fn short_hash(input: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hex::encode(hasher.finalize());
    digest[..12].to_string()
}
