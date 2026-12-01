use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::auth::{
    format_hyphenated_uuid, unix_now_secs, AccountKind, AccountProfile, AuthError, CapeInfo,
    SkinInfo, DEFAULT_MS_CLIENT_ID,
};

const MS_DEVICE_CODE_URL: &str =
    "https://login.microsoftonline.com/consumers/oauth2/v2.0/devicecode";
const MS_TOKEN_URL: &str = "https://login.microsoftonline.com/consumers/oauth2/v2.0/token";
const MS_SCOPE: &str = "XboxLive.signin offline_access";

const XBL_AUTH_URL: &str = "https://user.auth.xboxlive.com/user/authenticate";
const XSTS_AUTH_URL: &str = "https://xsts.auth.xboxlive.com/xsts/authorize";
const MC_LOGIN_WITH_XBOX_URL: &str =
    "https://api.minecraftservices.com/authentication/login_with_xbox";
const MC_ENTITLEMENTS_URL: &str = "https://api.minecraftservices.com/entitlements/mcstore";
const MC_PROFILE_URL: &str = "https://api.minecraftservices.com/minecraft/profile";

/// Returned to the UI after initiating Step 1a (Device Code request).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceCodeSession {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
    pub message: String,
    pub client_id: String,
}

/// Progress event payload emitted during the 5-step Microsoft authentication chain.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MicrosoftAuthProgressEvent {
    pub step: u8,
    pub total_steps: u8,
    pub title: String,
    pub detail: String,
    pub status: String, // "running" | "done" | "error"
}

#[derive(Debug, Deserialize)]
struct DeviceCodeRawResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default = "default_expires_in")]
    expires_in: u64,
    #[serde(default = "default_interval")]
    interval: u64,
    #[serde(default)]
    message: String,
}

fn default_expires_in() -> u64 {
    900
}

fn default_interval() -> u64 {
    5
}

#[derive(Debug, Clone, Deserialize)]
pub struct MsTokenResponse {
    pub access_token: String,
    #[serde(default)]
    pub refresh_token: Option<String>,
}

#[derive(Debug, Deserialize)]
struct MsOAuthErrorResponse {
    error: String,
    #[serde(default)]
    error_description: Option<String>,
}

#[derive(Debug, Clone)]
pub struct XblAuthResult {
    pub token: String,
    pub uhs: String,
}

#[derive(Debug, Clone)]
pub struct XstsAuthResult {
    pub token: String,
    pub uhs: String,
}

#[derive(Debug, Clone)]
pub struct MinecraftTokenResult {
    pub access_token: String,
    pub expires_in: u64,
    pub xuid: Option<String>,
}

#[derive(Debug, Deserialize)]
struct XboxAuthRawResponse {
    #[serde(rename = "Token")]
    token: String,
    #[serde(rename = "DisplayClaims")]
    display_claims: XboxDisplayClaims,
}

#[derive(Debug, Deserialize)]
struct XboxDisplayClaims {
    xui: Vec<XboxXuiClaim>,
}

#[derive(Debug, Deserialize)]
struct XboxXuiClaim {
    uhs: String,
}

#[derive(Debug, Deserialize)]
struct XstsErrorResponse {
    #[serde(rename = "XErr")]
    xerr: Option<u64>,
    #[serde(rename = "Message")]
    message: Option<String>,
}

#[derive(Debug, Deserialize)]
struct McLoginRawResponse {
    access_token: String,
    #[serde(default = "default_mc_expires")]
    expires_in: u64,
}

fn default_mc_expires() -> u64 {
    86400
}

#[derive(Debug, Deserialize)]
struct EntitlementsRawResponse {
    #[serde(default)]
    items: Vec<EntitlementItem>,
}

#[derive(Debug, Deserialize)]
struct EntitlementItem {
    name: String,
}

#[derive(Debug, Deserialize)]
struct McProfileRawResponse {
    id: String,
    name: String,
    #[serde(default)]
    skins: Vec<McProfileSkinRaw>,
    #[serde(default)]
    capes: Vec<McProfileCapeRaw>,
}

#[derive(Debug, Deserialize)]
struct McProfileSkinRaw {
    id: Option<String>,
    state: Option<String>,
    url: String,
    #[serde(default = "default_skin_variant")]
    variant: String,
}

fn default_skin_variant() -> String {
    "CLASSIC".to_string()
}

#[derive(Debug, Deserialize)]
struct McProfileCapeRaw {
    id: Option<String>,
    state: Option<String>,
    url: String,
    alias: Option<String>,
}

#[derive(Debug, Deserialize)]
struct JwtPayloadClaims {
    xuid: Option<String>,
    xid: Option<String>,
}

pub fn resolve_client_id(override_id: Option<&str>, stored_id: Option<&str>) -> String {
    override_id
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| stored_id.map(str::trim).filter(|s| !s.is_empty()))
        .map(ToOwned::to_owned)
        .or_else(|| {
            std::env::var("TMCL_MS_CLIENT_ID")
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
        .unwrap_or_else(|| DEFAULT_MS_CLIENT_ID.to_string())
}

/// Step 1a: Request a Microsoft OAuth 2.0 Device Code so the user can authorize in an external browser.
pub async fn start_device_code_flow(
    client: &reqwest::Client,
    client_id: &str,
) -> Result<DeviceCodeSession, AuthError> {
    let resp = client
        .post(MS_DEVICE_CODE_URL)
        .form(&[("client_id", client_id), ("scope", MS_SCOPE)])
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("请求 Microsoft Device Code 失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 Device Code 响应失败: {e}")))?;

    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<MsOAuthErrorResponse>(&body) {
            return Err(AuthError::MicrosoftOAuth(format!(
                "{}: {}",
                err.error,
                err.error_description.unwrap_or_default()
            )));
        }
        return Err(AuthError::MicrosoftOAuth(format!("HTTP {status}: {body}")));
    }

    let raw: DeviceCodeRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::MicrosoftOAuth(format!("解析 Device Code JSON 失败: {e}")))?;

    Ok(DeviceCodeSession {
        device_code: raw.device_code,
        user_code: raw.user_code,
        verification_uri: raw.verification_uri,
        expires_in: raw.expires_in,
        interval: raw.interval.max(1),
        message: raw.message,
        client_id: client_id.to_string(),
    })
}

/// Step 1b: Poll Microsoft OAuth 2.0 Token endpoint until the user finishes browser authorization.
pub async fn poll_device_code_token(
    client: &reqwest::Client,
    client_id: &str,
    device_code: &str,
    interval_secs: u64,
    expires_in_secs: u64,
    cancel_flag: &Arc<AtomicBool>,
) -> Result<MsTokenResponse, AuthError> {
    let deadline = Instant::now() + Duration::from_secs(expires_in_secs.max(60));
    let mut poll_interval = Duration::from_secs(interval_secs.max(2));

    loop {
        if cancel_flag.load(Ordering::Relaxed) {
            return Err(AuthError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Err(AuthError::DeviceCodeExpired);
        }

        // Sleep in small slices so user cancellation reacts promptly.
        let sleep_until = Instant::now() + poll_interval;
        while Instant::now() < sleep_until {
            if cancel_flag.load(Ordering::Relaxed) {
                return Err(AuthError::Cancelled);
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        let resp = client
            .post(MS_TOKEN_URL)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", client_id),
                ("device_code", device_code),
            ])
            .send()
            .await
            .map_err(|e| AuthError::Network(format!("轮询 Microsoft Token 失败: {e}")))?;

        let status = resp.status();
        let body = resp
            .text()
            .await
            .map_err(|e| AuthError::Network(format!("读取 Microsoft Token 响应失败: {e}")))?;

        if status.is_success() {
            return serde_json::from_str::<MsTokenResponse>(&body).map_err(|e| {
                AuthError::MicrosoftOAuth(format!("解析 Microsoft Token 响应失败: {e}"))
            });
        }

        if let Ok(oauth_err) = serde_json::from_str::<MsOAuthErrorResponse>(&body) {
            match oauth_err.error.as_str() {
                "authorization_pending" => continue,
                "slow_down" => {
                    poll_interval += Duration::from_secs(5);
                    continue;
                }
                "expired_token" => return Err(AuthError::DeviceCodeExpired),
                "authorization_declined" => {
                    return Err(AuthError::MicrosoftOAuth("用户拒绝了授权请求".to_string()));
                }
                _ => {
                    return Err(AuthError::MicrosoftOAuth(format!(
                        "{}: {}",
                        oauth_err.error,
                        oauth_err.error_description.unwrap_or_default()
                    )));
                }
            }
        }

        return Err(AuthError::MicrosoftOAuth(format!("HTTP {status}: {body}")));
    }
}

/// Refreshes an expired Microsoft OAuth 2.0 access token via `refresh_token`.
pub async fn refresh_microsoft_token(
    client: &reqwest::Client,
    client_id: &str,
    refresh_token: &str,
) -> Result<MsTokenResponse, AuthError> {
    let resp = client
        .post(MS_TOKEN_URL)
        .form(&[
            ("grant_type", "refresh_token"),
            ("client_id", client_id),
            ("refresh_token", refresh_token),
            ("scope", MS_SCOPE),
        ])
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("刷新 Microsoft Token 失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取刷新 Token 响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::MicrosoftOAuth(format!(
            "刷新 Microsoft 令牌失败 (HTTP {status}): {body}"
        )));
    }

    serde_json::from_str::<MsTokenResponse>(&body)
        .map_err(|e| AuthError::MicrosoftOAuth(format!("解析刷新 Token 响应失败: {e}")))
}

/// Step 2: Authenticate with Xbox Live (XBL) using the Microsoft Access Token to get XBL Token + UHS.
pub async fn authenticate_xbl(
    client: &reqwest::Client,
    ms_access_token: &str,
) -> Result<XblAuthResult, AuthError> {
    let payload = json!({
        "Properties": {
            "AuthMethod": "RPS",
            "SiteName": "user.auth.xboxlive.com",
            "RpsTicket": format!("d={ms_access_token}")
        },
        "RelyingParty": "http://auth.xboxlive.com",
        "TokenType": "JWT"
    });

    let resp = client
        .post(XBL_AUTH_URL)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("请求 Xbox Live 验证失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 Xbox Live 响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::XboxLive(format!("HTTP {status}: {body}")));
    }

    let raw: XboxAuthRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::XboxLive(format!("解析 XBL 响应失败: {e}")))?;

    let uhs = raw
        .display_claims
        .xui
        .into_iter()
        .next()
        .map(|claim| claim.uhs)
        .filter(|u| !u.is_empty())
        .ok_or_else(|| AuthError::XboxLive("XBL 响应缺少 UHS (User Hash)".to_string()))?;

    Ok(XblAuthResult {
        token: raw.token,
        uhs,
    })
}

/// Step 3: Authorize with Xbox Secure Token Service (XSTS) to obtain an XSTS Token for Minecraft Services.
pub async fn authorize_xsts(
    client: &reqwest::Client,
    xbl_token: &str,
    fallback_uhs: &str,
) -> Result<XstsAuthResult, AuthError> {
    let payload = json!({
        "Properties": {
            "SandboxId": "RETAIL",
            "UserTokens": [xbl_token]
        },
        "RelyingParty": "rp://api.minecraftservices.com/",
        "TokenType": "JWT"
    });

    let resp = client
        .post(XSTS_AUTH_URL)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("请求 XSTS 授权失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 XSTS 响应失败: {e}")))?;

    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<XstsErrorResponse>(&body) {
            if let Some(code) = err.xerr {
                return Err(AuthError::Xsts(describe_xsts_error(
                    code,
                    err.message.as_deref(),
                )));
            }
        }
        return Err(AuthError::Xsts(format!("HTTP {status}: {body}")));
    }

    let raw: XboxAuthRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::Xsts(format!("解析 XSTS 响应失败: {e}")))?;

    let uhs = raw
        .display_claims
        .xui
        .into_iter()
        .next()
        .map(|claim| claim.uhs)
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| fallback_uhs.to_string());

    Ok(XstsAuthResult {
        token: raw.token,
        uhs,
    })
}

/// Step 4: Exchange UHS + XSTS Token with Mojang (`login_with_xbox`) for a Minecraft Access Token.
pub async fn login_minecraft_with_xbox(
    client: &reqwest::Client,
    uhs: &str,
    xsts_token: &str,
) -> Result<MinecraftTokenResult, AuthError> {
    let payload = json!({
        "identityToken": format!("XBL3.0 x={uhs};{xsts_token}")
    });

    let resp = client
        .post(MC_LOGIN_WITH_XBOX_URL)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("请求 Mojang Minecraft 登录接口失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 Mojang 登录响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::MinecraftAuth(format!("HTTP {status}: {body}")));
    }

    let raw: McLoginRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::MinecraftAuth(format!("解析 Mojang 令牌响应失败: {e}")))?;

    let xuid = extract_xuid_from_jwt(&raw.access_token);

    Ok(MinecraftTokenResult {
        access_token: raw.access_token,
        expires_in: raw.expires_in,
        xuid,
    })
}

/// Step 5a: Verify Minecraft game ownership via `/entitlements/mcstore`.
pub async fn check_entitlements(
    client: &reqwest::Client,
    mc_access_token: &str,
) -> Result<Vec<String>, AuthError> {
    let resp = client
        .get(MC_ENTITLEMENTS_URL)
        .bearer_auth(mc_access_token)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("检查正版授权 (Entitlements) 失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 Entitlements 响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::ProfileFetch(format!(
            "检查正版授权失败 (HTTP {status}): {body}"
        )));
    }

    let raw: EntitlementsRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::ProfileFetch(format!("解析 Entitlements JSON 失败: {e}")))?;

    let owned_items: Vec<String> = raw.items.into_iter().map(|i| i.name).collect();
    let has_minecraft = owned_items
        .iter()
        .any(|name| matches!(name.as_str(), "product_minecraft" | "game_minecraft"));

    if !has_minecraft {
        return Err(AuthError::NoMinecraftEntitlement);
    }

    Ok(owned_items)
}

/// Step 5b: Fetch Minecraft player profile (UUID, username, active skin & cape).
pub async fn fetch_minecraft_profile(
    client: &reqwest::Client,
    mc_access_token: &str,
) -> Result<(String, String, Option<SkinInfo>, Option<CapeInfo>), AuthError> {
    let resp = client
        .get(MC_PROFILE_URL)
        .bearer_auth(mc_access_token)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("拉取 Minecraft 玩家 Profile 失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取 Minecraft Profile 响应失败: {e}")))?;

    if status.as_u16() == 404 {
        return Err(AuthError::NoMinecraftEntitlement);
    }

    if !status.is_success() {
        return Err(AuthError::ProfileFetch(format!("HTTP {status}: {body}")));
    }

    let raw: McProfileRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::ProfileFetch(format!("解析 Minecraft Profile JSON 失败: {e}")))?;

    let uuid = format_hyphenated_uuid(&raw.id)?;

    let active_skin = raw
        .skins
        .iter()
        .find(|s| s.state.as_deref() == Some("ACTIVE"))
        .or_else(|| raw.skins.first())
        .map(|s| SkinInfo {
            id: s.id.clone(),
            url: s.url.clone(),
            variant: s.variant.clone(),
            state: s.state.clone(),
        });

    let active_cape = raw
        .capes
        .iter()
        .find(|c| c.state.as_deref() == Some("ACTIVE"))
        .or_else(|| raw.capes.first())
        .map(|c| CapeInfo {
            id: c.id.clone(),
            url: c.url.clone(),
            alias: c.alias.clone(),
        });

    Ok((uuid, raw.name, active_skin, active_cape))
}

/// Executes Steps 2 -> 3 -> 4 -> 5 starting from an already-acquired Microsoft OAuth Access Token.
pub async fn complete_chain_from_ms_token<F>(
    client: &reqwest::Client,
    client_id: &str,
    ms_token: MsTokenResponse,
    existing_account_id: Option<String>,
    mut on_progress: F,
) -> Result<AccountProfile, AuthError>
where
    F: FnMut(MicrosoftAuthProgressEvent),
{
    // Step 2: Xbox Live (XBL)
    on_progress(MicrosoftAuthProgressEvent {
        step: 2,
        total_steps: 5,
        title: "Xbox Live (XBL) 验证".to_string(),
        detail: "正在使用 Microsoft Access Token 换取 XBL Token 与 UHS...".to_string(),
        status: "running".to_string(),
    });
    let xbl = authenticate_xbl(client, &ms_token.access_token).await?;
    on_progress(MicrosoftAuthProgressEvent {
        step: 2,
        total_steps: 5,
        title: "Xbox Live (XBL) 验证".to_string(),
        detail: "已获得 XBL Token 与 UHS".to_string(),
        status: "done".to_string(),
    });

    // Step 3: XSTS
    on_progress(MicrosoftAuthProgressEvent {
        step: 3,
        total_steps: 5,
        title: "XSTS 安全令牌授权".to_string(),
        detail: "正在请求 Xbox Secure Token Service (XSTS)...".to_string(),
        status: "running".to_string(),
    });
    let xsts = authorize_xsts(client, &xbl.token, &xbl.uhs).await?;
    on_progress(MicrosoftAuthProgressEvent {
        step: 3,
        total_steps: 5,
        title: "XSTS 安全令牌授权".to_string(),
        detail: "已获取 Minecraft 服务专属 XSTS Token".to_string(),
        status: "done".to_string(),
    });

    // Step 4: Mojang Minecraft Access Token
    on_progress(MicrosoftAuthProgressEvent {
        step: 4,
        total_steps: 5,
        title: "换取 Minecraft Access Token".to_string(),
        detail: "正在调用 Mojang login_with_xbox 接口...".to_string(),
        status: "running".to_string(),
    });
    let mc_token = login_minecraft_with_xbox(client, &xsts.uhs, &xsts.token).await?;
    on_progress(MicrosoftAuthProgressEvent {
        step: 4,
        total_steps: 5,
        title: "换取 Minecraft Access Token".to_string(),
        detail: "已换取合法的 Minecraft Access Token".to_string(),
        status: "done".to_string(),
    });

    // Step 5: Entitlements & Profile
    on_progress(MicrosoftAuthProgressEvent {
        step: 5,
        total_steps: 5,
        title: "验证正版授权与拉取玩家档案".to_string(),
        detail: "正在检查 Entitlements 并拉取玩家 UUID 与皮肤信息...".to_string(),
        status: "running".to_string(),
    });
    let _entitlements = check_entitlements(client, &mc_token.access_token).await?;
    let (uuid, username, skin, cape) =
        fetch_minecraft_profile(client, &mc_token.access_token).await?;
    on_progress(MicrosoftAuthProgressEvent {
        step: 5,
        total_steps: 5,
        title: "验证正版授权与拉取玩家档案".to_string(),
        detail: format!("认证完成：{username} ({uuid})"),
        status: "done".to_string(),
    });

    let now = unix_now_secs();
    Ok(AccountProfile {
        id: existing_account_id
            .unwrap_or_else(|| format!("msa-{}", uuid.replace('-', ""))),
        kind: AccountKind::Microsoft,
        username,
        uuid,
        access_token: mc_token.access_token,
        xuid: mc_token.xuid,
        refresh_token: ms_token.refresh_token,
        client_token: None,
        client_id: Some(client_id.to_string()),
        api_url: None,
        server_name: None,
        prefetched_meta_b64: None,
        skin,
        cape,
        has_game_ownership: true,
        expires_at: Some(now.saturating_add(mc_token.expires_in)),
        created_at: now,
        last_used_at: now,
    })
}

/// Refreshes a Microsoft account using its persisted `refresh_token`, re-running Steps 2–5.
pub async fn refresh_microsoft_account(
    client: &reqwest::Client,
    account: &AccountProfile,
) -> Result<AccountProfile, AuthError> {
    let refresh_token = account
        .refresh_token
        .as_deref()
        .filter(|s| !s.is_empty())
        .ok_or(AuthError::TokenExpired)?;

    let client_id = resolve_client_id(account.client_id.as_deref(), None);
    let mut ms_token = refresh_microsoft_token(client, &client_id, refresh_token).await?;
    if ms_token.refresh_token.is_none() {
        ms_token.refresh_token = Some(refresh_token.to_string());
    }

    let mut refreshed = complete_chain_from_ms_token(
        client,
        &client_id,
        ms_token,
        Some(account.id.clone()),
        |_| {},
    )
    .await?;
    refreshed.created_at = account.created_at;
    Ok(refreshed)
}

fn describe_xsts_error(code: u64, raw_msg: Option<&str>) -> String {
    match code {
        2148916233 => {
            "该微软账号尚未创建 Xbox 资料，请先登录 xbox.com 创建 Xbox 玩家代号（Gamertag）"
                .to_string()
        }
        2148916235 => "当前账号所在国家/地区暂不支持 Xbox Live 服务".to_string(),
        2148916236 | 2148916237 => {
            "该账号需要在 Xbox 官网完成成人年龄验证后才能继续登录".to_string()
        }
        2148916238 => {
            "该账号属于未成年人账号，必须由监护人将其加入微软家庭组并允许 Xbox 登录".to_string()
        }
        other => format!(
            "XErr {other}: {}",
            raw_msg.unwrap_or("未知 Xbox XSTS 授权错误")
        ),
    }
}

fn extract_xuid_from_jwt(jwt: &str) -> Option<String> {
    let payload_b64 = jwt.split('.').nth(1)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload_b64).ok()?;
    let claims: JwtPayloadClaims = serde_json::from_slice(&bytes).ok()?;
    claims.xuid.or(claims.xid)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xsts_known_error_codes_are_mapped() {
        assert!(describe_xsts_error(2148916233, None).contains("Xbox"));
        assert!(describe_xsts_error(2148916238, None).contains("家庭组"));
    }

    #[test]
    fn jwt_xuid_extraction_works() {
        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
        let payload = URL_SAFE_NO_PAD.encode(r#"{"xuid":"2535412345678901"}"#);
        let fake_jwt = format!("{header}.{payload}.sig");
        assert_eq!(
            extract_xuid_from_jwt(&fake_jwt).as_deref(),
            Some("2535412345678901")
        );
    }
}
