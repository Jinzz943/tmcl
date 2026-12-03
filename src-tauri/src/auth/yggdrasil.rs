use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::auth::types::{normalize_uuid, now_unix_secs, strip_uuid_dashes, YggdrasilServerInfo};

const ALI_HEADER: &str = "x-authlib-injector-api-location";

#[derive(Debug, Clone)]
pub struct YggdrasilProfile {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct YggdrasilAuthenticateOutput {
    pub access_token: String,
    pub client_token: String,
    pub selected_profile: Option<YggdrasilProfile>,
    pub available_profiles: Vec<YggdrasilProfile>,
}

#[derive(Debug, Clone)]
pub struct YggdrasilRefreshOutput {
    pub access_token: String,
    pub client_token: String,
    pub selected_profile: Option<YggdrasilProfile>,
}

#[derive(Debug, Clone, Default)]
pub struct ProfileTextures {
    pub skin_url: Option<String>,
    pub skin_model: Option<String>,
    pub cape_url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawServerMetadata {
    #[serde(default)]
    meta: Option<RawServerMeta>,
    #[serde(default, rename = "skinDomains")]
    skin_domains: Vec<String>,
    #[serde(default, rename = "signaturePublickey")]
    signature_publickey: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawServerMeta {
    #[serde(default, rename = "serverName")]
    server_name: Option<String>,
    #[serde(default, rename = "implementationName")]
    implementation_name: Option<String>,
    #[serde(default, rename = "implementationVersion")]
    implementation_version: Option<String>,
    #[serde(default)]
    links: Option<RawServerLinks>,
    #[serde(default, rename = "feature.non_email_login")]
    non_email_login: Option<bool>,
}

#[derive(Debug, Deserialize)]
struct RawServerLinks {
    #[serde(default)]
    homepage: Option<String>,
    #[serde(default)]
    register: Option<String>,
}

#[derive(Debug, Serialize)]
struct AuthenticateRequest<'a> {
    agent: AuthenticateAgent<'a>,
    username: &'a str,
    password: &'a str,
    #[serde(rename = "clientToken")]
    client_token: &'a str,
    #[serde(rename = "requestUser")]
    request_user: bool,
}

#[derive(Debug, Serialize)]
struct AuthenticateAgent<'a> {
    name: &'a str,
    version: u8,
}

#[derive(Debug, Deserialize)]
struct RawAuthenticateResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "clientToken")]
    client_token: Option<String>,
    #[serde(default, rename = "selectedProfile")]
    selected_profile: Option<RawProfile>,
    #[serde(default, rename = "availableProfiles")]
    available_profiles: Vec<RawProfile>,
}

#[derive(Debug, Serialize, Deserialize)]
struct RawProfile {
    id: String,
    name: String,
}

#[derive(Debug, Serialize)]
struct RefreshRequest<'a> {
    #[serde(rename = "accessToken")]
    access_token: &'a str,
    #[serde(rename = "clientToken")]
    client_token: &'a str,
    #[serde(rename = "requestUser")]
    request_user: bool,
    #[serde(
        skip_serializing_if = "Option::is_none",
        rename = "selectedProfile"
    )]
    selected_profile: Option<RawProfile>,
}

#[derive(Debug, Deserialize)]
struct RawRefreshResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "clientToken")]
    client_token: Option<String>,
    #[serde(default, rename = "selectedProfile")]
    selected_profile: Option<RawProfile>,
}

#[derive(Debug, Serialize)]
struct TokenPairRequest<'a> {
    #[serde(rename = "accessToken")]
    access_token: &'a str,
    #[serde(rename = "clientToken")]
    client_token: &'a str,
}

#[derive(Debug, Deserialize)]
struct YggdrasilErrorPayload {
    #[serde(default)]
    error: String,
    #[serde(default, rename = "errorMessage")]
    error_message: String,
    #[serde(default)]
    cause: Option<String>,
}

#[derive(Debug, Deserialize)]
struct SessionProfileResponse {
    #[serde(default)]
    properties: Vec<SessionProfileProperty>,
}

#[derive(Debug, Deserialize)]
struct SessionProfileProperty {
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct TexturesPayload {
    #[serde(default)]
    textures: TexturesInner,
}

#[derive(Debug, Default, Deserialize)]
struct TexturesInner {
    #[serde(default, rename = "SKIN")]
    skin: Option<TextureSkin>,
    #[serde(default, rename = "CAPE")]
    cape: Option<TextureCape>,
}

#[derive(Debug, Deserialize)]
struct TextureSkin {
    url: String,
    #[serde(default)]
    metadata: Option<TextureSkinMetadata>,
}

#[derive(Debug, Deserialize)]
struct TextureSkinMetadata {
    #[serde(default)]
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct TextureCape {
    url: String,
}

/// 规范化用户输入的皮肤站地址：无协议时按 Authlib-Injector 规范自动补全 HTTPS。
pub fn normalize_initial_url(raw: &str) -> Result<Url, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("请输入第三方皮肤站服务器地址".to_string());
    }

    let with_scheme = if trimmed.contains("://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };

    let parsed = Url::parse(&with_scheme)
        .map_err(|e| format!("皮肤站地址格式无效：{e}"))?;

    match parsed.scheme() {
        "https" | "http" => Ok(parsed),
        other => Err(format!("不支持的协议 `{other}`，仅支持 HTTPS/HTTP 地址")),
    }
}

/// 规范化 API 根路径（移除末尾多余斜杠）。
pub fn canonical_api_root(url: &Url) -> String {
    url.as_str().trim_end_matches('/').to_string()
}

/// 按照 Authlib-Injector 规范探测皮肤站服务器：
/// 1. 缺省协议自动补全 HTTPS；
/// 2. 跟随 3xx 重定向并检查 `X-Authlib-Injector-API-Location` (ALI) 响应头；
/// 3. 若 ALI 指向不同地址则再次 GET 获取真正的 API 根元数据；
/// 4. 校验 Yggdrasil 元数据并计算 Base64 预取串（用于 `-Dauthlibinjector.yggdrasil.prefetched`）。
pub async fn probe_yggdrasil_server(
    client: &reqwest::Client,
    raw_url: &str,
) -> Result<YggdrasilServerInfo, String> {
    let initial_url = normalize_initial_url(raw_url)?;

    let first_resp = client
        .get(initial_url.clone())
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| format!("无法连接皮肤站服务器：{e}"))?;

    if !first_resp.status().is_success() {
        return Err(format!(
            "探测皮肤站失败（HTTP {}），请检查服务器地址是否正确",
            first_resp.status()
        ));
    }

    let first_final_url = first_resp.url().clone();
    let ali_location = first_resp
        .headers()
        .get(ALI_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    let (api_url, raw_metadata_text) = if let Some(ali) = ali_location {
        let resolved = first_final_url
            .join(&ali)
            .map_err(|e| format!("解析 ALI 响应头 `{ali}` 失败：{e}"))?;

        if canonical_api_root(&resolved) != canonical_api_root(&first_final_url) {
            let meta_resp = client
                .get(resolved.clone())
                .header("Accept", "application/json")
                .send()
                .await
                .map_err(|e| format!("访问 ALI 指示的 API 地址失败：{e}"))?;

            if !meta_resp.status().is_success() {
                return Err(format!(
                    "访问 Yggdrasil API 根路径失败（HTTP {}）",
                    meta_resp.status()
                ));
            }
            let final_meta_url = meta_resp.url().clone();
            let text = meta_resp
                .text()
                .await
                .map_err(|e| format!("读取 Yggdrasil 元数据失败：{e}"))?;
            (final_meta_url, text)
        } else {
            let text = first_resp
                .text()
                .await
                .map_err(|e| format!("读取 Yggdrasil 元数据失败：{e}"))?;
            (first_final_url, text)
        }
    } else {
        let text = first_resp
            .text()
            .await
            .map_err(|e| format!("读取皮肤站响应失败：{e}"))?;
        (first_final_url, text)
    };

    let parsed: RawServerMetadata = serde_json::from_str(&raw_metadata_text).map_err(|_| {
        "该地址未返回有效的 Yggdrasil 元数据 JSON，也未包含 X-Authlib-Injector-API-Location 响应头，请确认输入的是支持外置登录的皮肤站地址".to_string()
    })?;

    if parsed.meta.is_none() && parsed.signature_publickey.is_none() && parsed.skin_domains.is_empty()
    {
        return Err("服务端返回的 JSON 不符合 Yggdrasil API 元数据规范".to_string());
    }

    let api_root = canonical_api_root(&api_url);
    let fallback_name = api_url
        .host_str()
        .map(ToString::to_string)
        .unwrap_or_else(|| api_root.clone());

    let meta = parsed.meta;
    let server_name = meta
        .as_ref()
        .and_then(|m| m.server_name.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(fallback_name);

    let prefetched_base64 = STANDARD.encode(raw_metadata_text.as_bytes());

    Ok(YggdrasilServerInfo {
        api_root,
        server_name,
        implementation_name: meta.as_ref().and_then(|m| m.implementation_name.clone()),
        implementation_version: meta.as_ref().and_then(|m| m.implementation_version.clone()),
        homepage: meta
            .as_ref()
            .and_then(|m| m.links.as_ref())
            .and_then(|l| l.homepage.clone()),
        register: meta
            .as_ref()
            .and_then(|m| m.links.as_ref())
            .and_then(|l| l.register.clone()),
        non_email_login: meta
            .as_ref()
            .and_then(|m| m.non_email_login)
            .unwrap_or(false),
        prefetched_base64,
        skin_domains: parsed.skin_domains,
        last_checked_at: now_unix_secs(),
    })
}

/// 调用 `POST {api_root}/authserver/authenticate` 执行皮肤站登录。
pub async fn authenticate(
    client: &reqwest::Client,
    api_root: &str,
    username: &str,
    password: &str,
    client_token: &str,
) -> Result<YggdrasilAuthenticateOutput, String> {
    let url = format!("{}/authserver/authenticate", api_root.trim_end_matches('/'));
    let payload = AuthenticateRequest {
        agent: AuthenticateAgent {
            name: "Minecraft",
            version: 1,
        },
        username,
        password,
        client_token,
        request_user: true,
    };

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("连接皮肤站认证接口失败：{e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format_yggdrasil_error(status.as_u16(), &body));
    }

    let raw: RawAuthenticateResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析皮肤站登录响应失败：{e}"))?;

    let selected_profile = match raw.selected_profile {
        Some(p) => Some(YggdrasilProfile {
            id: normalize_uuid(&p.id)?,
            name: p.name,
        }),
        None => None,
    };

    let mut available_profiles = Vec::with_capacity(raw.available_profiles.len());
    for p in raw.available_profiles {
        available_profiles.push(YggdrasilProfile {
            id: normalize_uuid(&p.id)?,
            name: p.name,
        });
    }

    Ok(YggdrasilAuthenticateOutput {
        access_token: raw.access_token,
        client_token: raw
            .client_token
            .unwrap_or_else(|| client_token.to_string()),
        selected_profile,
        available_profiles,
    })
}

/// 调用 `POST {api_root}/authserver/refresh` 刷新令牌或为未绑定令牌选择指定角色。
///
/// 注意：按 Yggdrasil 规范，仅在令牌尚未绑定角色时传入 `select_profile`；刷新已绑定令牌时必须传 `None`。
pub async fn refresh(
    client: &reqwest::Client,
    api_root: &str,
    access_token: &str,
    client_token: &str,
    select_profile: Option<(&str, &str)>,
) -> Result<YggdrasilRefreshOutput, String> {
    let url = format!("{}/authserver/refresh", api_root.trim_end_matches('/'));
    let payload = RefreshRequest {
        access_token,
        client_token,
        request_user: true,
        selected_profile: select_profile.map(|(id, name)| RawProfile {
            id: strip_uuid_dashes(id),
            name: name.to_string(),
        }),
    };

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        .map_err(|e| format!("刷新皮肤站令牌失败：{e}"))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(format_yggdrasil_error(status.as_u16(), &body));
    }

    let raw: RawRefreshResponse = resp
        .json()
        .await
        .map_err(|e| format!("解析皮肤站刷新响应失败：{e}"))?;

    let selected_profile = match raw.selected_profile {
        Some(p) => Some(YggdrasilProfile {
            id: normalize_uuid(&p.id)?,
            name: p.name,
        }),
        None => None,
    };

    Ok(YggdrasilRefreshOutput {
        access_token: raw.access_token,
        client_token: raw
            .client_token
            .unwrap_or_else(|| client_token.to_string()),
        selected_profile,
    })
}

/// 调用 `POST {api_root}/authserver/validate` 校验令牌是否有效。
pub async fn validate(
    client: &reqwest::Client,
    api_root: &str,
    access_token: &str,
    client_token: &str,
) -> Result<bool, String> {
    let url = format!("{}/authserver/validate", api_root.trim_end_matches('/'));
    let resp = client
        .post(&url)
        .json(&TokenPairRequest {
            access_token,
            client_token,
        })
        .send()
        .await
        .map_err(|e| format!("校验皮肤站令牌时网络异常：{e}"))?;

    if resp.status().is_success() {
        return Ok(true);
    }
    if resp.status().as_u16() == 403 || resp.status().as_u16() == 401 {
        return Ok(false);
    }

    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    Err(format_yggdrasil_error(status.as_u16(), &body))
}

/// 调用 `POST {api_root}/authserver/invalidate` 吊销令牌（尽力而为，用于登出/移除账号）。
pub async fn invalidate(
    client: &reqwest::Client,
    api_root: &str,
    access_token: &str,
    client_token: &str,
) -> Result<(), String> {
    let url = format!("{}/authserver/invalidate", api_root.trim_end_matches('/'));
    let _ = client
        .post(&url)
        .json(&TokenPairRequest {
            access_token,
            client_token,
        })
        .send()
        .await;
    Ok(())
}

/// 查询角色材质属性并解析皮肤/披风 URL 与模型类型（`classic` / `slim`）。
pub async fn fetch_profile_textures(
    client: &reqwest::Client,
    api_root: &str,
    uuid: &str,
) -> ProfileTextures {
    let unsigned = strip_uuid_dashes(uuid);
    let url = format!(
        "{}/sessionserver/session/minecraft/profile/{unsigned}",
        api_root.trim_end_matches('/')
    );

    let Ok(resp) = client.get(&url).send().await else {
        return ProfileTextures::default();
    };
    if !resp.status().is_success() {
        return ProfileTextures::default();
    }
    let Ok(profile) = resp.json::<SessionProfileResponse>().await else {
        return ProfileTextures::default();
    };

    let Some(prop) = profile.properties.iter().find(|p| p.name == "textures") else {
        return ProfileTextures::default();
    };

    parse_textures_base64(&prop.value).unwrap_or_default()
}

pub fn parse_textures_base64(encoded: &str) -> Option<ProfileTextures> {
    let cleaned: String = encoded.chars().filter(|c| !c.is_whitespace()).collect();
    let bytes = STANDARD.decode(&cleaned).ok()?;
    let payload: TexturesPayload = serde_json::from_slice(&bytes).ok()?;

    let skin_url = payload.textures.skin.as_ref().map(|s| s.url.clone());
    let skin_model = payload.textures.skin.as_ref().map(|s| {
        match s
            .metadata
            .as_ref()
            .and_then(|m| m.model.as_deref())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("slim") => "slim".to_string(),
            _ => "classic".to_string(),
        }
    });
    let cape_url = payload.textures.cape.map(|c| c.url);

    Some(ProfileTextures {
        skin_url,
        skin_model,
        cape_url,
    })
}

fn format_yggdrasil_error(status: u16, body: &str) -> String {
    if let Ok(err) = serde_json::from_str::<YggdrasilErrorPayload>(body) {
        let lower_msg = err.error_message.to_ascii_lowercase();
        if err.error == "ForbiddenOperationException" {
            if lower_msg.contains("invalid credentials")
                || lower_msg.contains("invalid username or password")
            {
                return format!("账号或密码错误（{}）", err.error_message);
            }
            if lower_msg.contains("invalid token") {
                return "皮肤站登录令牌已失效，请重新输入密码登录".to_string();
            }
        }
        if !err.error_message.is_empty() {
            if let Some(cause) = err.cause.filter(|c| !c.is_empty()) {
                return format!("{}（{}）", err.error_message, cause);
            }
            return err.error_message;
        }
        if !err.error.is_empty() {
            return format!("皮肤站认证失败：{}（HTTP {status}）", err.error);
        }
    }
    format!("皮肤站请求失败（HTTP {status}）：{body}")
}
