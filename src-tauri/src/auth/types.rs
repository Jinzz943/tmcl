use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use lighty_launcher::auth::UserProfile;
use serde::{Deserialize, Serialize};

/// 账号认证类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountType {
    Offline,
    Microsoft,
    AuthlibInjector,
}

/// 认证子系统全局配置（持久化到 `<data_dir>/auth_config.json`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthConfig {
    /// Microsoft Entra ID (Azure) 公共客户端应用的 Client ID。
    #[serde(default)]
    pub microsoft_client_id: String,
    /// 下载 authlib-injector.jar 时是否优先使用 BMCLAPI 镜像源。
    #[serde(default)]
    pub authlib_injector_mirror_enabled: bool,
}

impl Default for AuthConfig {
    fn default() -> Self {
        let env_client_id = std::env::var("TMCL_MSA_CLIENT_ID")
            .ok()
            .or_else(|| option_env!("TMCL_MSA_CLIENT_ID").map(ToString::to_string))
            .unwrap_or_default()
            .trim()
            .to_string();

        Self {
            microsoft_client_id: env_client_id,
            authlib_injector_mirror_enabled: false,
        }
    }
}

/// 暴露给前端的安全账号视图（绝不包含任何 accessToken / refreshToken 等凭据）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountSummary {
    pub id: String,
    pub account_type: AccountType,
    pub username: String,
    pub uuid: String,
    pub skin_url: Option<String>,
    pub skin_model: Option<String>,
    pub cape_url: Option<String>,
    pub xuid: Option<String>,
    pub expires_at: Option<u64>,
    pub yggdrasil_server_url: Option<String>,
    pub yggdrasil_server_name: Option<String>,
    pub yggdrasil_homepage: Option<String>,
    pub yggdrasil_register: Option<String>,
    pub yggdrasil_login_account: Option<String>,
    pub custom_uuid: bool,
    pub created_at: u64,
    pub last_used_at: u64,
    pub is_active: bool,
    pub needs_reauth: bool,
}

/// 本地持久化存储的完整账号记录（`Debug` 输出自动脱敏敏感令牌）。
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StoredAccount {
    pub id: String,
    pub account_type: AccountType,
    pub username: String,
    pub uuid: String,
    #[serde(default)]
    pub skin_url: Option<String>,
    #[serde(default)]
    pub skin_model: Option<String>,
    #[serde(default)]
    pub cape_url: Option<String>,
    #[serde(default)]
    pub access_token: Option<String>,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub client_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<u64>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub xuid: Option<String>,
    #[serde(default)]
    pub yggdrasil_server_url: Option<String>,
    #[serde(default)]
    pub yggdrasil_server_name: Option<String>,
    #[serde(default)]
    pub yggdrasil_homepage: Option<String>,
    #[serde(default)]
    pub yggdrasil_register: Option<String>,
    #[serde(default)]
    pub yggdrasil_login_account: Option<String>,
    #[serde(default)]
    pub yggdrasil_prefetched_metadata: Option<String>,
    #[serde(default)]
    pub custom_uuid: bool,
    #[serde(default)]
    pub created_at: u64,
    #[serde(default)]
    pub last_used_at: u64,
    #[serde(default)]
    pub needs_reauth: bool,
}

impl fmt::Debug for StoredAccount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredAccount")
            .field("id", &self.id)
            .field("account_type", &self.account_type)
            .field("username", &self.username)
            .field("uuid", &self.uuid)
            .field("access_token", &self.access_token.as_ref().map(|_| "[REDACTED]"))
            .field("refresh_token", &self.refresh_token.as_ref().map(|_| "[REDACTED]"))
            .field("yggdrasil_server_url", &self.yggdrasil_server_url)
            .field("needs_reauth", &self.needs_reauth)
            .finish()
    }
}

impl StoredAccount {
    pub fn to_summary(&self, active_account_id: Option<&str>) -> AccountSummary {
        AccountSummary {
            id: self.id.clone(),
            account_type: self.account_type,
            username: self.username.clone(),
            uuid: self.uuid.clone(),
            skin_url: self.skin_url.clone(),
            skin_model: self.skin_model.clone(),
            cape_url: self.cape_url.clone(),
            xuid: self.xuid.clone(),
            expires_at: self.expires_at,
            yggdrasil_server_url: self.yggdrasil_server_url.clone(),
            yggdrasil_server_name: self.yggdrasil_server_name.clone(),
            yggdrasil_homepage: self.yggdrasil_homepage.clone(),
            yggdrasil_register: self.yggdrasil_register.clone(),
            yggdrasil_login_account: self.yggdrasil_login_account.clone(),
            custom_uuid: self.custom_uuid,
            created_at: self.created_at,
            last_used_at: self.last_used_at,
            is_active: active_account_id == Some(self.id.as_str()),
            needs_reauth: self.needs_reauth,
        }
    }
}

/// 第三方皮肤站（Yggdrasil / Authlib-Injector）服务器元信息。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilServerInfo {
    /// 经 ALI 解析并规范化后的 Yggdrasil API 根路径（不带末尾斜杠）。
    pub api_root: String,
    pub server_name: String,
    #[serde(default)]
    pub implementation_name: Option<String>,
    #[serde(default)]
    pub implementation_version: Option<String>,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub register: Option<String>,
    #[serde(default)]
    pub non_email_login: bool,
    /// API 根路径响应原文（UTF-8 JSON）的 Base64 编码，用于 `-Dauthlibinjector.yggdrasil.prefetched`。
    pub prefetched_base64: String,
    #[serde(default)]
    pub skin_domains: Vec<String>,
    #[serde(default)]
    pub last_checked_at: u64,
}

/// 持久化账号数据库结构（`<data_dir>/accounts.json`）。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsStoreData {
    #[serde(default)]
    pub active_account_id: Option<String>,
    #[serde(default)]
    pub accounts: Vec<StoredAccount>,
    #[serde(default)]
    pub yggdrasil_servers: Vec<YggdrasilServerInfo>,
}

/// 返回给前端的账号模块总览快照。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountsSnapshot {
    pub accounts: Vec<AccountSummary>,
    pub active_account_id: Option<String>,
    pub auth_config: AuthConfig,
    pub yggdrasil_servers: Vec<YggdrasilServerInfo>,
}

/// 微软 Device Code 发起响应。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftDeviceCodeStart {
    pub flow_id: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: Option<String>,
}

/// 微软登录实时进度阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MicrosoftLoginStage {
    DeviceCode,
    Polling,
    ExchangingXbox,
    ExchangingXsts,
    ExchangingMinecraft,
    FetchingProfile,
    Completed,
    Failed,
    Cancelled,
}

/// 推送给前端的微软登录状态事件（事件名：`auth-microsoft-progress`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftLoginProgressEvent {
    pub flow_id: String,
    pub stage: MicrosoftLoginStage,
    pub message: String,
    pub user_code: Option<String>,
    pub verification_uri: Option<String>,
    pub account: Option<AccountSummary>,
    pub error: Option<String>,
}

/// 皮肤站多角色选择时的单个角色候选项。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilProfileOption {
    pub id: String,
    pub name: String,
    pub skin_url: Option<String>,
    pub skin_model: Option<String>,
}

/// 皮肤站登录结果：要么直接完成认证，要么进入多角色选择步骤。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum YggdrasilLoginResult {
    #[serde(rename_all = "camelCase")]
    Authenticated { account: AccountSummary },
    #[serde(rename_all = "camelCase")]
    SelectProfile {
        pending_session_id: String,
        server_name: String,
        api_root: String,
        profiles: Vec<YggdrasilProfileOption>,
    },
}

/// 本地 `authlib-injector.jar` 缓存状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthlibInjectorStatus {
    pub installed: bool,
    pub version: Option<String>,
    pub build_number: Option<u64>,
    pub jar_path: Option<String>,
    pub sha256: Option<String>,
    pub verified: bool,
}

/// 准备完毕可用于启动游戏进程的认证上下文。
pub struct PreparedLaunchAuth {
    pub account: AccountSummary,
    pub user_profile: UserProfile,
    pub user_type_override: Option<String>,
    pub jvm_options: Vec<(String, String)>,
}

pub fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 将 32 位无横杠或 36 位带横杠 UUID 字符串校验并规范化为小写标准 UUID。
pub fn normalize_uuid(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    let hex_only: String = trimmed.chars().filter(|&c| c != '-').collect();
    if hex_only.len() != 32 || !hex_only.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("UUID 格式无效，请输入 32 位十六进制字符或标准 36 位带连字符的 UUID".to_string());
    }
    if trimmed.len() == 36 {
        let bytes = trimmed.as_bytes();
        if bytes[8] != b'-' || bytes[13] != b'-' || bytes[18] != b'-' || bytes[23] != b'-' {
            return Err("UUID 连字符位置无效，标准格式应为 8-4-4-4-12".to_string());
        }
    } else if trimmed.len() != 32 {
        return Err("UUID 长度无效，应为 32 位或 36 位".to_string());
    }
    let lower = hex_only.to_ascii_lowercase();
    Ok(format!(
        "{}-{}-{}-{}-{}",
        &lower[0..8],
        &lower[8..12],
        &lower[12..16],
        &lower[16..20],
        &lower[20..32]
    ))
}

/// 去除 UUID 中的横杠并转为小写（用于 Mojang / Yggdrasil API）。
pub fn strip_uuid_dashes(uuid: &str) -> String {
    uuid.chars()
        .filter(|&c| c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}
