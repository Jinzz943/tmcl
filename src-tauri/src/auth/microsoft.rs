use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use serde::Deserialize;

use crate::auth::types::{normalize_uuid, now_unix_secs, MicrosoftLoginStage};

pub const DEFAULT_MS_OAUTH_BASE: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0";
pub const DEFAULT_XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
pub const DEFAULT_XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
pub const DEFAULT_MC_LOGIN_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
pub const DEFAULT_MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

/// 可配置的 Microsoft / Xbox Live / Minecraft 认证端点集合（默认指向官方地址，单元测试可注入本地 Mock 服务）。
#[derive(Debug, Clone)]
pub struct MicrosoftEndpoints {
    pub oauth_base: String,
    pub xbl_auth_url: String,
    pub xsts_auth_url: String,
    pub mc_login_url: String,
    pub mc_profile_url: String,
}

impl Default for MicrosoftEndpoints {
    fn default() -> Self {
        Self {
            oauth_base: DEFAULT_MS_OAUTH_BASE.to_string(),
            xbl_auth_url: DEFAULT_XBL_AUTH_URL.to_string(),
            xsts_auth_url: DEFAULT_XSTS_AUTH_URL.to_string(),
            mc_login_url: DEFAULT_MC_LOGIN_URL.to_string(),
            mc_profile_url: DEFAULT_MC_PROFILE_URL.to_string(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DeviceCodeGrant {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: Option<String>,
}

#[derive(Debug, Clone)]
pub struct MicrosoftAuthOutcome {
    pub username: String,
    pub uuid: String,
    pub mc_access_token: String,
    pub ms_refresh_token: Option<String>,
    pub expires_at: u64,
    pub xuid: Option<String>,
    pub skin_url: Option<String>,
    pub skin_model: Option<String>,
    pub cape_url: Option<String>,
}

#[derive(Debug)]
pub enum PollTokenError {
    Cancelled,
    Expired,
    Declined,
    Failed(String),
}

impl PollTokenError {
    pub fn into_message(self) -> String {
        match self {
            Self::Cancelled => "已取消微软账号登录".to_string(),
            Self::Expired => "设备授权码已过期，请重新发起微软登录".to_string(),
            Self::Declined => "你已在浏览器中拒绝了授权请求".to_string(),
            Self::Failed(msg) => msg,
        }
    }
}

#[derive(Debug, Deserialize)]
struct RawDeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "default_expires_in")]
    expires_in: u64,
    #[serde(default = "default_poll_interval")]
    interval: u64,
    #[serde(default)]
    message: Option<String>,
}

fn default_expires_in() -> u64 {
    900
}

fn default_poll_interval() -> u64 {
    5
}

#[derive(Debug, Deserialize)]
pub struct RawMicrosoftTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawOAuthErrorResponse {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: serde_json::Value,
}

#[derive(Debug, Deserialize)]
struct XstsErrorResponse {
    #[serde(rename = "XErr")]
    x_err: Option<u64>,
    #[serde(rename = "Message")]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MinecraftLoginResponse {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct MinecraftProfileResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<MinecraftSkinEntry>,
    #[serde(default)]
    capes: Vec<MinecraftCapeEntry>,
}

#[derive(Debug, Deserialize)]
struct MinecraftSkinEntry {
    #[serde(default)]
    state: String,
    url: String,
    #[serde(default)]
    variant: String,
}

#[derive(Debug, Deserialize)]
struct MinecraftCapeEntry {
    #[serde(default)]
    state: String,
    url: String,
}

#[derive(Debug, Deserialize)]
struct JwtHeader {
    alg: String,
}

#[derive(Debug, Deserialize)]
struct MinecraftJwtClaims {
    #[serde(default)]
    xuid: Option<String>,
    #[serde(default)]
    xid: Option<String>,
}

pub fn validate_client_id(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(
            "尚未配置 Microsoft Azure App Client ID，请先在微软登录卡片中填写并保存你的 Client ID"
                .to_string(),
        );
    }
    if trimmed.chars().any(char::is_whitespace) {
        return Err("Azure App Client ID 不能包含空格或换行符".to_string());
    }
    Ok(trimmed.to_string())
}

/// 第 1 步：请求 Microsoft OAuth 2.0 Device Code。
pub async fn request_device_code(
    client: &reqwest::Client,
    endpoints: &MicrosoftEndpoints,
    client_id: &str,
) -> Result<DeviceCodeGrant, String> {
    let url = format!("{}/devicecode", endpoints.oauth_base.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .form(&[
            ("client_id", client_id),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("无法连接 Microsoft 认证服务器：{e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if let Ok(oauth_err) = serde_json::from_str::<RawOAuthErrorResponse>(&body) {
            let desc = oauth_err.error_description.unwrap_or(oauth_err.error);
            return Err(format!("获取微软设备码失败（HTTP {status}）：{desc}"));
        }
        return Err(format!("获取微软设备码失败（HTTP {status}）：{body}"));
    }

    let raw: RawDeviceCodeResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析微软设备码响应失败：{e}"))?;

    Ok(DeviceCodeGrant {
        device_code: raw.device_code,
        user_code: raw.user_code,
        verification_uri: raw.verification_uri,
        expires_in: raw.expires_in.max(60),
        interval: raw.interval.max(1),
        message: raw.message,
    })
}

/// 第 2 步：轮询等待用户在浏览器中完成设备码授权（支持 `slow_down` 与实时取消）。
pub async fn poll_device_code_token(
    client: &reqwest::Client,
    endpoints: &MicrosoftEndpoints,
    client_id: &str,
    device_code: &str,
    initial_interval_secs: u64,
    expires_in_secs: u64,
    cancel_flag: Arc<AtomicBool>,
) -> Result<RawMicrosoftTokenResponse, PollTokenError> {
    let url = format!("{}/token", endpoints.oauth_base.trim_end_matches('/'));
    let deadline = Instant::now() + Duration::from_secs(expires_in_secs);
    let mut poll_interval = Duration::from_secs(initial_interval_secs.max(1));

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(PollTokenError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(PollTokenError::Expired);
        }

        // 以 200ms 步进休眠，确保用户点击取消后可立即中止轮询。
        let sleep_until = Instant::now() + poll_interval;
        while Instant::now() < sleep_until {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(PollTokenError::Cancelled);
            }
            if Instant::now() >= deadline {
                return Err(PollTokenError::Expired);
            }
            let remaining = sleep_until.saturating_duration_since(Instant::now());
            tokio::time::sleep(remaining.min(Duration::from_millis(200))).await;
        }

        let resp = client
            .post(&url)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", device_code),
            ])
            .send()
            .await
            .map_err(|e| PollTokenError::Failed(format!("轮询微软授权状态时网络异常：{e}")))?;

        if resp.status().is_success() {
            let token: RawMicrosoftTokenResponse = resp
                .json()
                .await
                .map_err(|e| PollTokenError::Failed(format!("解析微软令牌失败：{e}")))?;
            return Ok(token);
        }

        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<RawOAuthErrorResponse>(&body) {
            match err.error.as_str() {
                "authorization_pending" => continue,
                "slow_down" => {
                    // RFC 8628 Section 3.5: 收到 slow_down 后将轮询间隔增加 5 秒。
                    poll_interval += Duration::from_secs(5);
                    continue;
                }
                "authorization_declined" => return Err(PollTokenError::Declined),
                "expired_token" => return Err(PollTokenError::Expired),
                other => {
                    let detail = err.error_description.unwrap_or_else(|| other.to_string());
                    return Err(PollTokenError::Failed(format!(
                        "微软 OAuth 授权失败（{other}）：{detail}"
                    )));
                }
            }
        }

        return Err(PollTokenError::Failed(format!(
            "微软令牌端点返回异常（HTTP {status}）：{body}"
        )));
    }
}

/// 使用已保存的 Microsoft `refresh_token` 静默换取新的 Minecraft 令牌与最新角色档案。
pub async fn refresh_microsoft_session<F>(
    client: &reqwest::Client,
    endpoints: &MicrosoftEndpoints,
    client_id: &str,
    refresh_token: &str,
    on_stage: F,
) -> Result<MicrosoftAuthOutcome, String>
where
    F: Fn(MicrosoftLoginStage, &str),
{
    let url = format!("{}/token", endpoints.oauth_base.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", "XboxLive.signin offline_access"),
        ])
        .send()
        .await
        .map_err(|e| format!("刷新微软令牌时网络异常：{e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        if let Ok(err) = serde_json::from_str::<RawOAuthErrorResponse>(&body) {
            if err.error == "invalid_grant" {
                return Err("微软刷新令牌已过期或已撤销，请重新执行微软登录".to_string());
            }
            let detail = err.error_description.unwrap_or(err.error);
            return Err(format!("刷新微软令牌失败（HTTP {status}）：{detail}"));
        }
        return Err(format!("刷新微软令牌失败（HTTP {status}）：{body}"));
    }

    let mut ms_token: RawMicrosoftTokenResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析微软刷新令牌响应失败：{e}"))?;

    if ms_token.refresh_token.is_none() {
        ms_token.refresh_token = Some(refresh_token.to_string());
    }

    exchange_microsoft_token_to_minecraft(client, endpoints, ms_token, on_stage).await
}

/// 第 3~6 步：将 Microsoft Access Token 依次换取 XBL -> XSTS -> Minecraft Token -> Minecraft Profile。
pub async fn exchange_microsoft_token_to_minecraft<F>(
    client: &reqwest::Client,
    endpoints: &MicrosoftEndpoints,
    ms_token: RawMicrosoftTokenResponse,
    on_stage: F,
) -> Result<MicrosoftAuthOutcome, String>
where
    F: Fn(MicrosoftLoginStage, &str),
{
    // 3. Xbox Live
    on_stage(
        MicrosoftLoginStage::ExchangingXbox,
        "正在验证 Xbox Live 身份...",
    );
    let xbl_resp = client
        .post(&endpoints.xbl_auth_url)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "Properties": {
                "AuthMethod": "RPS",
                "SiteName": "user.auth.xboxlive.com",
                "RpsTicket": format!("d={}", ms_token.access_token)
            },
            "RelyingParty": "http://auth.xboxlive.com",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("请求 Xbox Live 认证失败：{e}"))?;

    if !xbl_resp.status().is_success() {
        let status = xbl_resp.status();
        let body = xbl_resp.text().await.unwrap_or_default();
        return Err(format!("Xbox Live 认证失败（HTTP {status}）：{body}"));
    }

    let xbl: XboxAuthResponse = xbl_resp
        .json()
        .await
        .map_err(|e| format!("解析 Xbox Live 响应失败：{e}"))?;

    // 4. XSTS
    on_stage(MicrosoftLoginStage::ExchangingXsts, "正在获取 XSTS 安全令牌...");
    let xsts_resp = client
        .post(&endpoints.xsts_auth_url)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "Properties": {
                "SandboxId": "RETAIL",
                "UserTokens": [xbl.token]
            },
            "RelyingParty": "rp://api.minecraftservices.com/",
            "TokenType": "JWT"
        }))
        .send()
        .await
        .map_err(|e| format!("请求 XSTS 授权失败：{e}"))?;

    if !xsts_resp.status().is_success() {
        let status = xsts_resp.status();
        let body = xsts_resp.text().await.unwrap_or_default();
        return Err(format_xsts_error(status.as_u16(), &body));
    }

    let xsts: XboxAuthResponse = xsts_resp
        .json()
        .await
        .map_err(|e| format!("解析 XSTS 响应失败：{e}"))?;

    let uhs = xsts
        .display_claims
        .get("xui")
        .and_then(|v| v.get(0))
        .and_then(|v| v.get("uhs"))
        .and_then(|v| v.as_str())
        .or_else(|| {
            xbl.display_claims
                .get("xui")
                .and_then(|v| v.get(0))
                .and_then(|v| v.get("uhs"))
                .and_then(|v| v.as_str())
        })
        .ok_or_else(|| "Xbox 响应缺少 UHS 用户哈希字段".to_string())?;

    // 5. Minecraft Services Login
    on_stage(
        MicrosoftLoginStage::ExchangingMinecraft,
        "正在登录 Minecraft 正版服务...",
    );
    let mc_login_resp = client
        .post(&endpoints.mc_login_url)
        .header("Accept", "application/json")
        .json(&serde_json::json!({
            "identityToken": format!("XBL3.0 x={uhs};{}", xsts.token)
        }))
        .send()
        .await
        .map_err(|e| format!("登录 Minecraft 服务失败：{e}"))?;

    if !mc_login_resp.status().is_success() {
        let status = mc_login_resp.status();
        let body = mc_login_resp.text().await.unwrap_or_default();
        return Err(format!(
            "Minecraft 服务登录失败（HTTP {status}）：{body}"
        ));
    }

    let mc_login: MinecraftLoginResponse = mc_login_resp
        .json()
        .await
        .map_err(|e| format!("解析 Minecraft 登录令牌失败：{e}"))?;

    let xuid = decode_xuid_from_jwt(&mc_login.access_token);
    let expires_at = now_unix_secs().saturating_add(mc_login.expires_in.unwrap_or(86_400));

    // 6. Minecraft Profile
    on_stage(
        MicrosoftLoginStage::FetchingProfile,
        "正在拉取 Minecraft 正版档案与皮肤...",
    );
    let profile_resp = client
        .get(&endpoints.mc_profile_url)
        .bearer_auth(&mc_login.access_token)
        .send()
        .await
        .map_err(|e| format!("获取 Minecraft 玩家档案失败：{e}"))?;

    if profile_resp.status().as_u16() == 404 {
        return Err(
            "该微软账号尚未拥有 Minecraft: Java Edition，或尚未在官网创建游戏角色名".to_string(),
        );
    }

    if !profile_resp.status().is_success() {
        let status = profile_resp.status();
        let body = profile_resp.text().await.unwrap_or_default();
        return Err(format!(
            "读取 Minecraft 玩家档案失败（HTTP {status}）：{body}"
        ));
    }

    let profile: MinecraftProfileResponse = profile_resp
        .json()
        .await
        .map_err(|e| format!("解析 Minecraft 玩家档案失败：{e}"))?;

    let uuid = normalize_uuid(&profile.id)?;
    let active_skin = profile
        .skins
        .iter()
        .find(|s| s.state.eq_ignore_ascii_case("ACTIVE"))
        .or_else(|| profile.skins.first());
    let skin_url = active_skin.map(|s| s.url.clone());
    let skin_model = active_skin.map(|s| {
        if s.variant.eq_ignore_ascii_case("SLIM") {
            "slim".to_string()
        } else {
            "classic".to_string()
        }
    });
    let cape_url = profile
        .capes
        .iter()
        .find(|c| c.state.eq_ignore_ascii_case("ACTIVE"))
        .map(|c| c.url.clone());

    Ok(MicrosoftAuthOutcome {
        username: profile.name,
        uuid,
        mc_access_token: mc_login.access_token,
        ms_refresh_token: ms_token.refresh_token,
        expires_at,
        xuid,
        skin_url,
        skin_model,
        cape_url,
    })
}

fn format_xsts_error(status: u16, body: &str) -> String {
    if let Ok(parsed) = serde_json::from_str::<XstsErrorResponse>(body) {
        if let Some(code) = parsed.x_err {
            return match code {
                2148916233 => {
                    "该微软账号尚未创建 Xbox 玩家档案，请先前往 xbox.com 登录并创建档案后再试"
                        .to_string()
                }
                2148916235 => "当前微软账号所在国家/地区暂不支持 Xbox Live 服务".to_string(),
                2148916236 | 2148916237 => {
                    "该微软账号需要先在 Xbox 官网完成成人身份验证后才能登录".to_string()
                }
                2148916238 => {
                    "该账号为未成年人账号，需由成年人将其加入 Microsoft 家庭组并开启 Xbox 联机权限"
                        .to_string()
                }
                other => {
                    let msg = parsed.message.unwrap_or_default();
                    format!("XSTS 授权被拒绝（XErr {other}）：{msg}")
                }
            };
        }
    }
    format!("XSTS 授权失败（HTTP {status}）：{body}")
}

/// 从 Minecraft Access Token JWT 中解析 `xuid` / `xid` 声明。
pub fn decode_xuid_from_jwt(token: &str) -> Option<String> {
    let mut parts = token.split('.');
    let header_b64 = parts.next()?;
    let payload_b64 = parts.next()?;

    let header_bytes = URL_SAFE_NO_PAD.decode(header_b64).ok()?;
    let header: JwtHeader = serde_json::from_slice(&header_bytes).ok()?;
    if !matches!(header.alg.as_str(), "RS256" | "HS256") {
        return None;
    }

    let payload_bytes = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let claims: MinecraftJwtClaims = serde_json::from_slice(&payload_bytes).ok()?;
    claims.xuid.or(claims.xid)
}
