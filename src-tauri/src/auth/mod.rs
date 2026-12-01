pub mod microsoft;
pub mod offline;
pub mod store;
pub mod yggdrasil;

use std::time::{SystemTime, UNIX_EPOCH};

use lighty_launcher::auth::{AuthProvider, SecretString, UserProfile};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Default public Azure Entra ID application Client ID for Microsoft OAuth 2.0 Device Code Flow.
/// Can be overridden via `TMCL_MS_CLIENT_ID` environment variable or in the launcher UI.
pub const DEFAULT_MS_CLIENT_ID: &str = "c36a9fb6-4f2a-41ff-90bd-ae7cc92031eb";

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("无效输入: {0}")]
    InvalidInput(String),

    #[error("网络请求失败: {0}")]
    Network(String),

    #[error("Microsoft OAuth 授权失败: {0}")]
    MicrosoftOAuth(String),

    #[error("登录已取消")]
    Cancelled,

    #[error("设备码已过期，请重新获取")]
    DeviceCodeExpired,

    #[error("Xbox Live (XBL) 验证失败: {0}")]
    XboxLive(String),

    #[error("Xbox XSTS 授权失败: {0}")]
    Xsts(String),

    #[error("Mojang Minecraft 令牌换取失败: {0}")]
    MinecraftAuth(String),

    #[error("该微软账号未拥有 Minecraft Java 版正版授权（Entitlements 校验未通过）")]
    NoMinecraftEntitlement,

    #[error("拉取玩家 Profile 失败: {0}")]
    ProfileFetch(String),

    #[error("外置登录（Yggdrasil）失败: {0}")]
    Yggdrasil(String),

    #[error("Authlib-Injector 组件异常: {0}")]
    AuthlibInjector(String),

    #[error("账户不存在: {0}")]
    AccountNotFound(String),

    #[error("令牌已过期且无法自动刷新，请重新登录")]
    TokenExpired,

    #[error("本地存储读写失败: {0}")]
    Storage(String),
}

impl From<AuthError> for String {
    fn from(value: AuthError) -> Self {
        value.to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountKind {
    Microsoft,
    Offline,
    AuthlibInjector,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkinInfo {
    pub id: Option<String>,
    pub url: String,
    pub variant: String,
    pub state: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CapeInfo {
    pub id: Option<String>,
    pub url: String,
    pub alias: Option<String>,
}

/// Full persisted account record stored in `<data_dir>/accounts.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub id: String,
    pub kind: AccountKind,
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    #[serde(default)]
    pub xuid: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub client_token: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub api_url: Option<String>,
    #[serde(default)]
    pub server_name: Option<String>,
    #[serde(default)]
    pub prefetched_meta_b64: Option<String>,
    #[serde(default)]
    pub skin: Option<SkinInfo>,
    #[serde(default)]
    pub cape: Option<CapeInfo>,
    #[serde(default)]
    pub has_game_ownership: bool,
    #[serde(default)]
    pub expires_at: Option<u64>,
    pub created_at: u64,
    pub last_used_at: u64,
}

/// Frontend-safe account projection (never leaks full access/refresh tokens to UI state).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountView {
    pub id: String,
    pub kind: AccountKind,
    pub username: String,
    pub uuid: String,
    pub user_type: String,
    pub token_preview: String,
    pub xuid: Option<String>,
    pub api_url: Option<String>,
    pub server_name: Option<String>,
    pub has_prefetched_meta: bool,
    pub skin: Option<SkinInfo>,
    pub cape: Option<CapeInfo>,
    pub has_game_ownership: bool,
    pub expires_at: Option<u64>,
    pub is_expired: bool,
    pub can_refresh: bool,
    pub created_at: u64,
    pub last_used_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountListResponse {
    pub accounts: Vec<AccountView>,
    pub active_account_id: Option<String>,
    pub ms_client_id: String,
    pub authlib_injector: yggdrasil::AuthlibInjectorStatus,
}

impl AccountProfile {
    pub fn user_type(&self) -> &'static str {
        match self.kind {
            AccountKind::Microsoft => "msa",
            AccountKind::Offline => "legacy",
            AccountKind::AuthlibInjector => "mojang",
        }
    }

    pub fn is_expired(&self) -> bool {
        let Some(exp) = self.expires_at else {
            return false;
        };
        // Treat token as expired 120 seconds early so refreshes happen proactively.
        unix_now_secs().saturating_add(120) >= exp
    }

    pub fn to_view(&self) -> AccountView {
        AccountView {
            id: self.id.clone(),
            kind: self.kind,
            username: self.username.clone(),
            uuid: self.uuid.clone(),
            user_type: self.user_type().to_string(),
            token_preview: mask_token(&self.access_token),
            xuid: self.xuid.clone(),
            api_url: self.api_url.clone(),
            server_name: self.server_name.clone(),
            has_prefetched_meta: self
                .prefetched_meta_b64
                .as_deref()
                .is_some_and(|s| !s.is_empty()),
            skin: self.skin.clone(),
            cape: self.cape.clone(),
            has_game_ownership: self.has_game_ownership,
            expires_at: self.expires_at,
            is_expired: self.is_expired(),
            can_refresh: match self.kind {
                AccountKind::Microsoft => self.refresh_token.is_some(),
                AccountKind::AuthlibInjector => {
                    self.api_url.is_some() && !self.access_token.is_empty()
                }
                AccountKind::Offline => false,
            },
            created_at: self.created_at,
            last_used_at: self.last_used_at,
        }
    }
}

/// Resolved credentials + JVM injection parameters handed to the game launcher.
#[derive(Debug, Clone)]
pub struct LaunchCredentials {
    pub kind: AccountKind,
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: Option<String>,
    pub user_type: String,
    pub client_id: Option<String>,
    pub refresh_token: Option<String>,
    pub api_url: Option<String>,
    /// Extra JVM options as `(key_without_dash, value)` for `lighty-launcher`'s `with_jvm_options()`.
    /// For Authlib-Injector this contains:
    /// - `("javaagent:<jar_path>", "<api_url>")` -> `-javaagent:<jar_path>=<api_url>`
    /// - `("Dauthlibinjector.yggdrasil.prefetched", "<base64>")` -> `-Dauthlibinjector.yggdrasil.prefetched=<base64>`
    pub jvm_options: Vec<(String, String)>,
}

impl LaunchCredentials {
    pub fn to_lighty_user_profile(&self) -> UserProfile {
        let provider = match self.kind {
            AccountKind::Offline => AuthProvider::Offline,
            AccountKind::Microsoft => AuthProvider::Microsoft {
                client_id: self
                    .client_id
                    .clone()
                    .unwrap_or_else(|| DEFAULT_MS_CLIENT_ID.to_string()),
                refresh_token: self
                    .refresh_token
                    .as_ref()
                    .map(|rt| SecretString::from(rt.clone())),
            },
            AccountKind::AuthlibInjector => AuthProvider::Custom {
                base_url: self.api_url.clone().unwrap_or_default(),
            },
        };

        UserProfile {
            id: None,
            username: self.username.clone(),
            uuid: self.uuid.clone(),
            access_token: Some(SecretString::from(self.access_token.clone())),
            xuid: self.xuid.clone(),
            email: None,
            email_verified: false,
            money: None,
            role: None,
            banned: false,
            provider,
        }
    }
}

pub fn unix_now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Normalizes a 32-char hex or hyphenated UUID into lowercase canonical hyphenated format.
pub fn format_hyphenated_uuid(raw: &str) -> Result<String, AuthError> {
    let compact: String = raw.trim().chars().filter(|c| *c != '-').collect();
    if compact.len() != 32 || !compact.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(AuthError::InvalidInput(format!(
            "无效的 UUID 格式: {raw}"
        )));
    }
    let lower = compact.to_ascii_lowercase();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &lower[0..8],
        &lower[8..12],
        &lower[12..16],
        &lower[16..20],
        &lower[20..32]
    ))
}

pub fn strip_uuid_hyphens(uuid: &str) -> String {
    uuid.chars()
        .filter(|c| *c != '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

pub fn mask_token(token: &str) -> String {
    let trimmed = token.trim();
    if trimmed.is_empty() {
        return "(empty)".to_string();
    }
    if trimmed.len() <= 12 {
        return format!("{}***", &trimmed[..trimmed.len().min(4)]);
    }
    format!(
        "{}...{}",
        &trimmed[..6],
        &trimmed[trimmed.len().saturating_sub(4)..]
    )
}
