use std::fs;
use std::path::{Path, PathBuf};

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};

use crate::auth::{
    format_hyphenated_uuid, strip_uuid_hyphens, unix_now_secs, AccountKind, AccountProfile,
    AuthError, CapeInfo, SkinInfo,
};

const AUTHLIB_INJECTOR_LATEST_MIRROR: &str =
    "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/artifact/latest.json";
const AUTHLIB_INJECTOR_LATEST_OFFICIAL: &str =
    "https://authlib-injector.yushi.moe/artifact/latest.json";
const ALI_HEADER: &str = "x-authlib-injector-api-location";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilServerInfo {
    pub api_url: String,
    pub server_name: String,
    pub implementation_name: Option<String>,
    pub implementation_version: Option<String>,
    pub homepage: Option<String>,
    pub register_url: Option<String>,
    pub skin_domains: Vec<String>,
    pub prefetched_meta_b64: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct YggdrasilProfileChoice {
    pub id: String,
    pub uuid: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "camelCase")]
pub enum YggdrasilLoginOutcome {
    Authenticated {
        account: crate::auth::AccountView,
    },
    SelectProfile {
        api_url: String,
        server_name: String,
        prefetched_meta_b64: String,
        access_token: String,
        client_token: String,
        profiles: Vec<YggdrasilProfileChoice>,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthlibInjectorStatus {
    pub installed: bool,
    pub jar_path: String,
    pub version: Option<String>,
    pub sha256: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ApiRootMetaRaw {
    #[serde(default)]
    meta: ApiRootMetaDetails,
    #[serde(rename = "skinDomains", default)]
    skin_domains: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct ApiRootMetaDetails {
    #[serde(rename = "serverName")]
    server_name: Option<String>,
    #[serde(rename = "implementationName")]
    implementation_name: Option<String>,
    #[serde(rename = "implementationVersion")]
    implementation_version: Option<String>,
    #[serde(default)]
    links: ApiRootLinks,
}

#[derive(Debug, Default, Deserialize)]
struct ApiRootLinks {
    homepage: Option<String>,
    register: Option<String>,
}

#[derive(Debug, Deserialize)]
struct YggdrasilErrorResponse {
    #[serde(default)]
    error: String,
    #[serde(rename = "errorMessage", default)]
    error_message: String,
}

#[derive(Debug, Deserialize)]
struct YggdrasilAuthRawResponse {
    #[serde(rename = "accessToken")]
    access_token: String,
    #[serde(rename = "clientToken")]
    client_token: Option<String>,
    #[serde(rename = "selectedProfile")]
    selected_profile: Option<YggdrasilProfileRaw>,
    #[serde(rename = "availableProfiles", default)]
    available_profiles: Vec<YggdrasilProfileRaw>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
struct YggdrasilProfileRaw {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize)]
struct YggdrasilSessionProfileRaw {
    #[serde(default)]
    properties: Vec<YggdrasilPropertyRaw>,
}

#[derive(Debug, Deserialize)]
struct YggdrasilPropertyRaw {
    name: String,
    value: String,
}

#[derive(Debug, Deserialize)]
struct DecodedTexturesPayload {
    #[serde(default)]
    textures: DecodedTexturesMap,
}

#[derive(Debug, Default, Deserialize)]
struct DecodedTexturesMap {
    #[serde(rename = "SKIN")]
    skin: Option<DecodedSkinTexture>,
    #[serde(rename = "CAPE")]
    cape: Option<DecodedCapeTexture>,
}

#[derive(Debug, Deserialize)]
struct DecodedSkinTexture {
    url: String,
    #[serde(default)]
    metadata: Option<DecodedSkinMetadata>,
}

#[derive(Debug, Deserialize)]
struct DecodedSkinMetadata {
    model: Option<String>,
}

#[derive(Debug, Deserialize)]
struct DecodedCapeTexture {
    url: String,
}

#[derive(Debug, Deserialize)]
struct AuthlibInjectorArtifactMeta {
    version: String,
    download_url: String,
    #[serde(default)]
    checksums: Option<AuthlibInjectorChecksums>,
}

#[derive(Debug, Deserialize)]
struct AuthlibInjectorChecksums {
    sha256: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedInjectorMeta {
    version: String,
    sha256: String,
}

/// Normalizes a user-supplied Yggdrasil URL by ensuring an HTTP(S) scheme.
pub fn normalize_api_input(raw: &str) -> Result<String, AuthError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(AuthError::InvalidInput("外置登录服务器地址不能为空".to_string()));
    }
    let with_scheme = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else {
        format!("https://{trimmed}")
    };
    Ok(with_scheme)
}

/// Follows the Authlib-Injector Launcher Spec (ALI `X-Authlib-Injector-API-Location` discovery)
/// and prefetches the API Root JSON metadata (Base64-encoded for JVM injection).
pub async fn discover_yggdrasil_server(
    client: &reqwest::Client,
    raw_url: &str,
) -> Result<YggdrasilServerInfo, AuthError> {
    let initial_url = normalize_api_input(raw_url)?;
    let resp = client
        .get(&initial_url)
        .header("Accept", "application/json")
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("连接外置登录服务器失败: {e}")))?;

    let final_url = resp.url().clone();
    let ali_header = resp
        .headers()
        .get(ALI_HEADER)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);

    let (resolved_api_url, meta_body) = if let Some(location) = ali_header {
        let resolved = final_url
            .join(&location)
            .map_err(|e| AuthError::Yggdrasil(format!("解析 ALI 头部地址失败: {e}")))?;
        let ali_url = ensure_trailing_slash(resolved.as_str());
        let ali_resp = client
            .get(&ali_url)
            .header("Accept", "application/json")
            .send()
            .await
            .map_err(|e| AuthError::Network(format!("请求 Yggdrasil API Root 失败: {e}")))?;
        if !ali_resp.status().is_success() {
            return Err(AuthError::Yggdrasil(format!(
                "Yggdrasil API Root 返回 HTTP {}",
                ali_resp.status()
            )));
        }
        let body = ali_resp
            .text()
            .await
            .map_err(|e| AuthError::Network(format!("读取 API Root 元数据失败: {e}")))?;
        (ali_url, body)
    } else {
        if !resp.status().is_success() {
            return Err(AuthError::Yggdrasil(format!(
                "验证服务器返回 HTTP {}",
                resp.status()
            )));
        }
        let body = resp
            .text()
            .await
            .map_err(|e| AuthError::Network(format!("读取验证服务器元数据失败: {e}")))?;
        (ensure_trailing_slash(final_url.as_str()), body)
    };

    let parsed: ApiRootMetaRaw = serde_json::from_str(&meta_body).map_err(|e| {
        AuthError::Yggdrasil(format!(
            "该地址不是有效的 Yggdrasil / Authlib-Injector API Root: {e}"
        ))
    })?;

    let prefetched_meta_b64 = STANDARD.encode(meta_body.as_bytes());
    let server_name = parsed
        .meta
        .server_name
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| resolved_api_url.clone());

    Ok(YggdrasilServerInfo {
        api_url: resolved_api_url,
        server_name,
        implementation_name: parsed.meta.implementation_name,
        implementation_version: parsed.meta.implementation_version,
        homepage: parsed.meta.links.homepage,
        register_url: parsed.meta.links.register,
        skin_domains: parsed.skin_domains,
        prefetched_meta_b64,
    })
}

/// Authenticates against `{api_root}/authserver/authenticate`.
/// Returns either a ready `AccountProfile` or a list of selectable character profiles.
pub async fn authenticate_yggdrasil(
    client: &reqwest::Client,
    server: &YggdrasilServerInfo,
    username: &str,
    password: &str,
) -> Result<Result<AccountProfile, (String, String, Vec<YggdrasilProfileChoice>)>, AuthError> {
    let trimmed_user = username.trim();
    if trimmed_user.is_empty() || password.is_empty() {
        return Err(AuthError::InvalidInput("账号与密码均不能为空".to_string()));
    }

    let client_token = uuid::Uuid::new_v4().simple().to_string();
    let endpoint = format!("{}authserver/authenticate", ensure_trailing_slash(&server.api_url));

    let payload = json!({
        "username": trimmed_user,
        "password": password,
        "clientToken": client_token,
        "requestUser": true,
        "agent": {
            "name": "Minecraft",
            "version": 1
        }
    });

    let resp = client
        .post(&endpoint)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("请求外置登录认证接口失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取外置登录响应失败: {e}")))?;

    if !status.is_success() {
        if let Ok(err) = serde_json::from_str::<YggdrasilErrorResponse>(&body) {
            let msg = if !err.error_message.is_empty() {
                err.error_message
            } else {
                err.error
            };
            return Err(AuthError::Yggdrasil(msg));
        }
        return Err(AuthError::Yggdrasil(format!("HTTP {status}: {body}")));
    }

    let raw: YggdrasilAuthRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::Yggdrasil(format!("解析外置登录响应失败: {e}")))?;

    let returned_client_token = raw.client_token.unwrap_or(client_token);

    if let Some(selected) = raw.selected_profile {
        let profile = build_yggdrasil_account(
            client,
            server,
            raw.access_token,
            returned_client_token,
            &selected.id,
            &selected.name,
            None,
        )
        .await?;
        return Ok(Ok(profile));
    }

    if raw.available_profiles.is_empty() {
        return Err(AuthError::Yggdrasil(
            "该外置登录账号下尚未创建任何游戏角色，请先前往皮肤站创建角色".to_string(),
        ));
    }

    if raw.available_profiles.len() == 1 {
        let only = &raw.available_profiles[0];
        let bound = select_and_bind_profile(
            client,
            server,
            &raw.access_token,
            &returned_client_token,
            &only.id,
            &only.name,
        )
        .await?;
        return Ok(Ok(bound));
    }

    let choices: Vec<YggdrasilProfileChoice> = raw
        .available_profiles
        .into_iter()
        .filter_map(|p| {
            let uuid = format_hyphenated_uuid(&p.id).ok()?;
            Some(YggdrasilProfileChoice {
                id: p.id,
                uuid,
                name: p.name,
            })
        })
        .collect();

    Ok(Err((raw.access_token, returned_client_token, choices)))
}

/// Binds a specific character profile to an existing Yggdrasil accessToken via `/authserver/refresh`.
pub async fn select_and_bind_profile(
    client: &reqwest::Client,
    server: &YggdrasilServerInfo,
    access_token: &str,
    client_token: &str,
    profile_id: &str,
    profile_name: &str,
) -> Result<AccountProfile, AuthError> {
    let endpoint = format!("{}authserver/refresh", ensure_trailing_slash(&server.api_url));
    let payload = json!({
        "accessToken": access_token,
        "clientToken": client_token,
        "requestUser": true,
        "selectedProfile": {
            "id": strip_uuid_hyphens(profile_id),
            "name": profile_name
        }
    });

    let resp = client
        .post(&endpoint)
        .header("Accept", "application/json")
        .json(&payload)
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("绑定角色失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取绑定角色响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::Yggdrasil(format!(
            "绑定外置登录角色失败 (HTTP {status}): {body}"
        )));
    }

    let raw: YggdrasilAuthRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::Yggdrasil(format!("解析刷新响应失败: {e}")))?;

    let selected = raw.selected_profile.unwrap_or(YggdrasilProfileRaw {
        id: profile_id.to_string(),
        name: profile_name.to_string(),
    });

    build_yggdrasil_account(
        client,
        server,
        raw.access_token,
        raw.client_token.unwrap_or_else(|| client_token.to_string()),
        &selected.id,
        &selected.name,
        None,
    )
    .await
}

/// Validates and refreshes a stored Yggdrasil account token + server prefetched metadata + skin.
pub async fn refresh_yggdrasil_account(
    client: &reqwest::Client,
    account: &AccountProfile,
) -> Result<AccountProfile, AuthError> {
    let api_url = account
        .api_url
        .as_deref()
        .ok_or_else(|| AuthError::Yggdrasil("账户缺少外置登录 API 地址".to_string()))?;

    let server = discover_yggdrasil_server(client, api_url).await?;
    let client_token = account
        .client_token
        .clone()
        .unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string());

    // First check whether the existing token is still valid.
    let validate_endpoint = format!("{}authserver/validate", ensure_trailing_slash(&server.api_url));
    let validate_ok = client
        .post(&validate_endpoint)
        .json(&json!({
            "accessToken": account.access_token,
            "clientToken": client_token
        }))
        .send()
        .await
        .map(|r| r.status().is_success())
        .unwrap_or(false);

    if validate_ok {
        let mut updated = account.clone();
        updated.api_url = Some(server.api_url.clone());
        updated.server_name = Some(server.server_name.clone());
        updated.prefetched_meta_b64 = Some(server.prefetched_meta_b64.clone());
        if let Some((skin, cape)) =
            fetch_yggdrasil_textures(client, &server.api_url, &account.uuid).await
        {
            updated.skin = skin;
            updated.cape = cape;
        }
        updated.last_used_at = unix_now_secs();
        return Ok(updated);
    }

    // Otherwise try /authserver/refresh.
    let refresh_endpoint = format!("{}authserver/refresh", ensure_trailing_slash(&server.api_url));
    let resp = client
        .post(&refresh_endpoint)
        .header("Accept", "application/json")
        .json(&json!({
            "accessToken": account.access_token,
            "clientToken": client_token,
            "requestUser": true
        }))
        .send()
        .await
        .map_err(|e| AuthError::Network(format!("刷新外置登录令牌失败: {e}")))?;

    let status = resp.status();
    let body = resp
        .text()
        .await
        .map_err(|e| AuthError::Network(format!("读取外置登录刷新响应失败: {e}")))?;

    if !status.is_success() {
        return Err(AuthError::TokenExpired);
    }

    let raw: YggdrasilAuthRawResponse = serde_json::from_str(&body)
        .map_err(|e| AuthError::Yggdrasil(format!("解析外置登录刷新响应失败: {e}")))?;

    let selected = raw.selected_profile.unwrap_or(YggdrasilProfileRaw {
        id: strip_uuid_hyphens(&account.uuid),
        name: account.username.clone(),
    });

    let mut refreshed = build_yggdrasil_account(
        client,
        &server,
        raw.access_token,
        raw.client_token.unwrap_or(client_token),
        &selected.id,
        &selected.name,
        Some(account.id.clone()),
    )
    .await?;
    refreshed.created_at = account.created_at;
    Ok(refreshed)
}

async fn build_yggdrasil_account(
    client: &reqwest::Client,
    server: &YggdrasilServerInfo,
    access_token: String,
    client_token: String,
    raw_profile_id: &str,
    profile_name: &str,
    existing_id: Option<String>,
) -> Result<AccountProfile, AuthError> {
    let uuid = format_hyphenated_uuid(raw_profile_id)?;
    let (skin, cape) = fetch_yggdrasil_textures(client, &server.api_url, &uuid)
        .await
        .unwrap_or((None, None));
    let now = unix_now_secs();

    Ok(AccountProfile {
        id: existing_id.unwrap_or_else(|| {
            format!(
                "ygg-{}-{}",
                strip_uuid_hyphens(&uuid),
                &uuid::Uuid::new_v4().simple().to_string()[..8]
            )
        }),
        kind: AccountKind::AuthlibInjector,
        username: profile_name.to_string(),
        uuid,
        access_token,
        xuid: None,
        refresh_token: None,
        client_token: Some(client_token),
        client_id: None,
        api_url: Some(server.api_url.clone()),
        server_name: Some(server.server_name.clone()),
        prefetched_meta_b64: Some(server.prefetched_meta_b64.clone()),
        skin,
        cape,
        has_game_ownership: true,
        expires_at: None,
        created_at: now,
        last_used_at: now,
    })
}

async fn fetch_yggdrasil_textures(
    client: &reqwest::Client,
    api_url: &str,
    uuid: &str,
) -> Option<(Option<SkinInfo>, Option<CapeInfo>)> {
    let undashed = strip_uuid_hyphens(uuid);
    let url = format!(
        "{}sessionserver/session/minecraft/profile/{undashed}",
        ensure_trailing_slash(api_url)
    );
    let resp = client.get(&url).send().await.ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let profile: YggdrasilSessionProfileRaw = resp.json().await.ok()?;
    let textures_prop = profile
        .properties
        .into_iter()
        .find(|p| p.name == "textures")?;
    let decoded_bytes = STANDARD.decode(textures_prop.value.trim()).ok()?;
    let decoded: DecodedTexturesPayload = serde_json::from_slice(&decoded_bytes).ok()?;

    let skin = decoded.textures.skin.map(|s| SkinInfo {
        id: None,
        url: s.url,
        variant: match s.metadata.and_then(|m| m.model).as_deref() {
            Some("slim") => "SLIM".to_string(),
            _ => "CLASSIC".to_string(),
        },
        state: Some("ACTIVE".to_string()),
    });

    let cape = decoded.textures.cape.map(|c| CapeInfo {
        id: None,
        url: c.url,
        alias: None,
    });

    Some((skin, cape))
}

pub fn authlib_injector_jar_path(data_dir: &Path) -> PathBuf {
    data_dir
        .join("authlib-injector")
        .join("authlib-injector.jar")
}

fn authlib_injector_meta_path(data_dir: &Path) -> PathBuf {
    data_dir
        .join("authlib-injector")
        .join("authlib-injector.meta.json")
}

pub fn get_authlib_injector_status(data_dir: &Path) -> AuthlibInjectorStatus {
    let jar_path = authlib_injector_jar_path(data_dir);
    let installed = jar_path.is_file();
    let meta: Option<CachedInjectorMeta> = fs::read_to_string(authlib_injector_meta_path(data_dir))
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok());

    AuthlibInjectorStatus {
        installed,
        jar_path: jar_path.to_string_lossy().to_string(),
        version: meta.as_ref().map(|m| m.version.clone()),
        sha256: meta.as_ref().map(|m| m.sha256.clone()),
    }
}

/// Ensures `authlib-injector.jar` exists locally, downloading from BMCLAPI mirror (with official fallback)
/// and verifying its SHA-256 checksum when missing or when `force_update` is true.
pub async fn ensure_authlib_injector_jar(
    client: &reqwest::Client,
    data_dir: &Path,
    force_update: bool,
) -> Result<AuthlibInjectorStatus, AuthError> {
    let jar_path = authlib_injector_jar_path(data_dir);
    if !force_update && jar_path.is_file() {
        return Ok(get_authlib_injector_status(data_dir));
    }

    let artifact = fetch_latest_artifact_meta(client).await?;
    let resp = client
        .get(&artifact.download_url)
        .send()
        .await
        .map_err(|e| AuthError::AuthlibInjector(format!("下载 authlib-injector.jar 失败: {e}")))?;

    if !resp.status().is_success() {
        return Err(AuthError::AuthlibInjector(format!(
            "下载 authlib-injector.jar 返回 HTTP {}",
            resp.status()
        )));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| AuthError::AuthlibInjector(format!("读取 jar 数据流失败: {e}")))?;

    let computed_sha256 = sha256_hex(&bytes);
    if let Some(expected) = artifact.checksums.and_then(|c| c.sha256) {
        if !expected.eq_ignore_ascii_case(&computed_sha256) {
            return Err(AuthError::AuthlibInjector(format!(
                "authlib-injector.jar SHA-256 校验失败: 期望 {expected}, 实际 {computed_sha256}"
            )));
        }
    }

    if let Some(parent) = jar_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| AuthError::Storage(format!("创建 authlib-injector 目录失败: {e}")))?;
    }

    let tmp_path = jar_path.with_extension("jar.tmp");
    fs::write(&tmp_path, &bytes)
        .map_err(|e| AuthError::Storage(format!("写入 authlib-injector 临时文件失败: {e}")))?;
    fs::rename(&tmp_path, &jar_path)
        .map_err(|e| AuthError::Storage(format!("保存 authlib-injector.jar 失败: {e}")))?;

    let cached_meta = CachedInjectorMeta {
        version: artifact.version.clone(),
        sha256: computed_sha256.clone(),
    };
    if let Ok(meta_json) = serde_json::to_string_pretty(&cached_meta) {
        let _ = fs::write(authlib_injector_meta_path(data_dir), meta_json);
    }

    Ok(AuthlibInjectorStatus {
        installed: true,
        jar_path: jar_path.to_string_lossy().to_string(),
        version: Some(artifact.version),
        sha256: Some(computed_sha256),
    })
}

async fn fetch_latest_artifact_meta(
    client: &reqwest::Client,
) -> Result<AuthlibInjectorArtifactMeta, AuthError> {
    let urls = [
        AUTHLIB_INJECTOR_LATEST_MIRROR,
        AUTHLIB_INJECTOR_LATEST_OFFICIAL,
    ];
    let mut last_err = String::new();

    for url in urls {
        match client.get(url).send().await {
            Ok(resp) if resp.status().is_success() => {
                if let Ok(meta) = resp.json::<AuthlibInjectorArtifactMeta>().await {
                    return Ok(meta);
                }
            }
            Ok(resp) => {
                last_err = format!("{url} -> HTTP {}", resp.status());
            }
            Err(e) => {
                last_err = format!("{url} -> {e}");
            }
        }
    }

    Err(AuthError::AuthlibInjector(format!(
        "无法获取 authlib-injector 最新版本元数据 ({last_err})"
    )))
}

/// Builds JVM option pairs `(key_without_dash, value)` for `lighty-launcher`'s `with_jvm_options()`.
///
/// `lighty-launch`'s `format_jvm_option` turns:
/// - `("javaagent:<jar>", "<api_url>")` -> `-javaagent:<jar>=<api_url>`
/// - `("Dauthlibinjector.side", "client")` -> `-Dauthlibinjector.side=client`
/// - `("Dauthlibinjector.yggdrasil.prefetched", "<b64>")` -> `-Dauthlibinjector.yggdrasil.prefetched=<b64>`
pub fn build_authlib_injector_jvm_options(
    jar_path: &Path,
    api_url: &str,
    prefetched_meta_b64: Option<&str>,
) -> Vec<(String, String)> {
    let normalized_jar = jar_path.to_string_lossy().replace('\\', "/");
    let mut opts = vec![
        (format!("javaagent:{normalized_jar}"), api_url.to_string()),
        ("Dauthlibinjector.side".to_string(), "client".to_string()),
    ];

    if let Some(b64) = prefetched_meta_b64.filter(|s| !s.is_empty()) {
        opts.push((
            "Dauthlibinjector.yggdrasil.prefetched".to_string(),
            b64.to_string(),
        ));
    }

    opts
}

fn ensure_trailing_slash(url: &str) -> String {
    if url.ends_with('/') {
        url.to_string()
    } else {
        format!("{url}/")
    }
}

fn sha256_hex(data: &[u8]) -> String {
    let digest = Sha256::digest(data);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_expected_javaagent_jvm_options() {
        let opts = build_authlib_injector_jvm_options(
            Path::new("C:\\Users\\demo\\tmcl\\authlib-injector\\authlib-injector.jar"),
            "https://littleskin.cn/api/yggdrasil/",
            Some("eyJtZXRhIjp7fX0="),
        );
        assert_eq!(
            opts[0],
            (
                "javaagent:C:/Users/demo/tmcl/authlib-injector/authlib-injector.jar".to_string(),
                "https://littleskin.cn/api/yggdrasil/".to_string()
            )
        );
        assert_eq!(
            opts[1],
            ("Dauthlibinjector.side".to_string(), "client".to_string())
        );
        assert_eq!(
            opts[2],
            (
                "Dauthlibinjector.yggdrasil.prefetched".to_string(),
                "eyJtZXRhIjp7fX0=".to_string()
            )
        );
    }
}
