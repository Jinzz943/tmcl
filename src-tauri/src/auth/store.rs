use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::auth::{
    microsoft, offline, unix_now_secs, yggdrasil, AccountKind, AccountListResponse, AccountProfile,
    AuthError, LaunchCredentials, DEFAULT_MS_CLIENT_ID,
};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountStore {
    pub active_account_id: Option<String>,
    #[serde(default)]
    pub ms_client_id: Option<String>,
    #[serde(default)]
    pub accounts: Vec<AccountProfile>,
}

impl AccountStore {
    pub fn load(data_dir: &Path) -> Self {
        let path = accounts_file_path(data_dir);
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), AuthError> {
        fs::create_dir_all(data_dir)
            .map_err(|e| AuthError::Storage(format!("创建数据目录失败: {e}")))?;

        let path = accounts_file_path(data_dir);
        let tmp_path = path.with_extension("json.tmp");
        let content = serde_json::to_string_pretty(self)
            .map_err(|e| AuthError::Storage(format!("序列化账户数据失败: {e}")))?;

        fs::write(&tmp_path, content)
            .map_err(|e| AuthError::Storage(format!("写入账户临时文件失败: {e}")))?;
        fs::rename(&tmp_path, &path)
            .map_err(|e| AuthError::Storage(format!("保存 accounts.json 失败: {e}")))?;
        Ok(())
    }

    pub fn upsert_and_activate(&mut self, account: AccountProfile) -> AccountProfile {
        let id = account.id.clone();
        if let Some(existing) = self.accounts.iter_mut().find(|a| {
            a.id == account.id
                || (a.kind == account.kind
                    && a.uuid == account.uuid
                    && a.api_url == account.api_url)
        }) {
            let preserved_id = existing.id.clone();
            let preserved_created = existing.created_at;
            *existing = account.clone();
            existing.id = preserved_id.clone();
            existing.created_at = preserved_created;
            self.active_account_id = Some(preserved_id);
            return existing.clone();
        }

        self.accounts.push(account.clone());
        self.active_account_id = Some(id);
        account
    }

    pub fn set_active(&mut self, account_id: &str) -> Result<AccountProfile, AuthError> {
        let account = self
            .accounts
            .iter_mut()
            .find(|a| a.id == account_id)
            .ok_or_else(|| AuthError::AccountNotFound(account_id.to_string()))?;
        account.last_used_at = unix_now_secs();
        self.active_account_id = Some(account.id.clone());
        Ok(account.clone())
    }

    pub fn remove(&mut self, account_id: &str) -> Result<(), AuthError> {
        let before = self.accounts.len();
        self.accounts.retain(|a| a.id != account_id);
        if self.accounts.len() == before {
            return Err(AuthError::AccountNotFound(account_id.to_string()));
        }
        if self.active_account_id.as_deref() == Some(account_id) {
            self.active_account_id = self.accounts.first().map(|a| a.id.clone());
        }
        Ok(())
    }

    pub fn find(&self, account_id: &str) -> Option<&AccountProfile> {
        self.accounts.iter().find(|a| a.id == account_id)
    }

    pub fn resolve_account(&self, account_id: Option<&str>) -> Option<&AccountProfile> {
        if let Some(id) = account_id.filter(|s| !s.trim().is_empty()) {
            return self.find(id);
        }
        if let Some(active_id) = self.active_account_id.as_deref() {
            if let Some(acc) = self.find(active_id) {
                return Some(acc);
            }
        }
        self.accounts.first()
    }

    pub fn to_list_response(&self, data_dir: &Path) -> AccountListResponse {
        let ms_client_id = microsoft::resolve_client_id(None, self.ms_client_id.as_deref());
        AccountListResponse {
            accounts: self.accounts.iter().map(AccountProfile::to_view).collect(),
            active_account_id: self.active_account_id.clone(),
            ms_client_id: if ms_client_id.is_empty() {
                DEFAULT_MS_CLIENT_ID.to_string()
            } else {
                ms_client_id
            },
            authlib_injector: yggdrasil::get_authlib_injector_status(data_dir),
        }
    }
}

/// Resolves valid launch credentials (`username`, `uuid`, `accessToken`, and any `-javaagent` JVM args)
/// for the given account, automatically refreshing expired Microsoft / Yggdrasil tokens and ensuring
/// `authlib-injector.jar` is present when using an external auth server.
pub async fn prepare_launch_credentials(
    client: &reqwest::Client,
    data_dir: &Path,
    account: &AccountProfile,
) -> Result<(AccountProfile, LaunchCredentials), AuthError> {
    match account.kind {
        AccountKind::Offline => {
            let mut updated = account.clone();
            updated.last_used_at = unix_now_secs();
            let token = if updated.access_token.trim().is_empty() {
                offline::OFFLINE_ACCESS_TOKEN_PLACEHOLDER.to_string()
            } else {
                updated.access_token.clone()
            };
            let creds = LaunchCredentials {
                kind: AccountKind::Offline,
                username: updated.username.clone(),
                uuid: updated.uuid.clone(),
                access_token: token,
                xuid: None,
                user_type: "legacy".to_string(),
                client_id: None,
                refresh_token: None,
                api_url: None,
                jvm_options: Vec::new(),
            };
            Ok((updated, creds))
        }
        AccountKind::Microsoft => {
            let active = if account.is_expired() || account.access_token.trim().is_empty() {
                microsoft::refresh_microsoft_account(client, account).await?
            } else {
                let mut cloned = account.clone();
                cloned.last_used_at = unix_now_secs();
                cloned
            };

            let creds = LaunchCredentials {
                kind: AccountKind::Microsoft,
                username: active.username.clone(),
                uuid: active.uuid.clone(),
                access_token: active.access_token.clone(),
                xuid: active.xuid.clone(),
                user_type: "msa".to_string(),
                client_id: active.client_id.clone(),
                refresh_token: active.refresh_token.clone(),
                api_url: None,
                jvm_options: Vec::new(),
            };
            Ok((active, creds))
        }
        AccountKind::AuthlibInjector => {
            let refreshed = yggdrasil::refresh_yggdrasil_account(client, account).await?;
            let api_url = refreshed
                .api_url
                .as_deref()
                .ok_or_else(|| AuthError::Yggdrasil("账户缺少外置登录 API 地址".to_string()))?;

            let injector = yggdrasil::ensure_authlib_injector_jar(client, data_dir, false).await?;
            let jvm_options = yggdrasil::build_authlib_injector_jvm_options(
                Path::new(&injector.jar_path),
                api_url,
                refreshed.prefetched_meta_b64.as_deref(),
            );

            let creds = LaunchCredentials {
                kind: AccountKind::AuthlibInjector,
                username: refreshed.username.clone(),
                uuid: refreshed.uuid.clone(),
                access_token: refreshed.access_token.clone(),
                xuid: None,
                user_type: "mojang".to_string(),
                client_id: None,
                refresh_token: None,
                api_url: Some(api_url.to_string()),
                jvm_options,
            };
            Ok((refreshed, creds))
        }
    }
}

fn accounts_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("accounts.json")
}
