use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::auth::types::{now_unix_secs, AuthlibInjectorStatus};

pub const AUTHLIB_INJECTOR_OFFICIAL_LATEST: &str =
    "https://authlib-injector.yushi.moe/artifact/latest.json";
pub const AUTHLIB_INJECTOR_BMCLAPI_LATEST: &str =
    "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/artifact/latest.json";

const OFFICIAL_ORIGIN: &str = "https://authlib-injector.yushi.moe/";
const BMCLAPI_MIRROR_PREFIX: &str = "https://bmclapi2.bangbang93.com/mirrors/authlib-injector/";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct CachedInjectorMetadata {
    version: String,
    build_number: u64,
    sha256: String,
    downloaded_at: u64,
    source_url: String,
}

#[derive(Debug, Deserialize)]
struct LatestArtifactResponse {
    build_number: u64,
    version: String,
    download_url: String,
    checksums: LatestArtifactChecksums,
}

#[derive(Debug, Deserialize)]
struct LatestArtifactChecksums {
    sha256: String,
}

fn injector_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("authlib-injector")
}

fn injector_jar_path(data_dir: &Path) -> PathBuf {
    injector_dir(data_dir).join("authlib-injector.jar")
}

fn injector_meta_path(data_dir: &Path) -> PathBuf {
    injector_dir(data_dir).join("metadata.json")
}

/// 查询本地 `authlib-injector.jar` 缓存与 SHA-256 校验状态。
pub fn inspect_local_injector(data_dir: &Path) -> AuthlibInjectorStatus {
    let jar_path = injector_jar_path(data_dir);
    let meta_path = injector_meta_path(data_dir);
    if !jar_path.is_file() {
        return AuthlibInjectorStatus {
            installed: false,
            version: None,
            build_number: None,
            jar_path: None,
            sha256: None,
            verified: false,
        };
    }

    let meta = fs::read_to_string(&meta_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<CachedInjectorMetadata>(&raw).ok());

    let actual_sha256 = sha256_file(&jar_path).ok();
    let verified = match (&meta, &actual_sha256) {
        (Some(m), Some(actual)) => actual.eq_ignore_ascii_case(&m.sha256),
        _ => false,
    };

    AuthlibInjectorStatus {
        installed: true,
        version: meta.as_ref().map(|m| m.version.clone()),
        build_number: meta.as_ref().map(|m| m.build_number),
        jar_path: Some(jar_path.to_string_lossy().to_string()),
        sha256: actual_sha256.or_else(|| meta.map(|m| m.sha256)),
        verified,
    }
}

/// 确保本地存在经过 SHA-256 校验的 `authlib-injector.jar`，缺失或损坏时自动从官方/镜像下载。
pub async fn ensure_authlib_injector(
    client: &reqwest::Client,
    data_dir: &Path,
    prefer_mirror: bool,
    force_refresh: bool,
) -> Result<AuthlibInjectorStatus, String> {
    if !force_refresh {
        let local = inspect_local_injector(data_dir);
        if local.installed && local.verified {
            return Ok(local);
        }
    }

    let endpoints = if prefer_mirror {
        [
            (AUTHLIB_INJECTOR_BMCLAPI_LATEST, true),
            (AUTHLIB_INJECTOR_OFFICIAL_LATEST, false),
        ]
    } else {
        [
            (AUTHLIB_INJECTOR_OFFICIAL_LATEST, false),
            (AUTHLIB_INJECTOR_BMCLAPI_LATEST, true),
        ]
    };

    ensure_authlib_injector_from_endpoints(client, data_dir, &endpoints).await
}

/// 支持自定义元数据端点列表（便于单元测试与镜像扩展）。
pub(crate) async fn ensure_authlib_injector_from_endpoints(
    client: &reqwest::Client,
    data_dir: &Path,
    endpoints: &[(&str, bool)],
) -> Result<AuthlibInjectorStatus, String> {
    let dir = injector_dir(data_dir);
    fs::create_dir_all(&dir).map_err(|e| format!("创建 authlib-injector 目录失败：{e}"))?;

    let mut errors = Vec::new();
    for &(metadata_url, is_bmclapi_mirror) in endpoints {
        match download_from_metadata_endpoint(client, data_dir, metadata_url, is_bmclapi_mirror)
            .await
        {
            Ok(status) => return Ok(status),
            Err(err) => errors.push(format!("{metadata_url}: {err}")),
        }
    }

    Err(format!(
        "无法下载 authlib-injector.jar，所有来源均失败：\n{}",
        errors.join("\n")
    ))
}

async fn download_from_metadata_endpoint(
    client: &reqwest::Client,
    data_dir: &Path,
    metadata_url: &str,
    is_bmclapi_mirror: bool,
) -> Result<AuthlibInjectorStatus, String> {
    let artifact: LatestArtifactResponse = client
        .get(metadata_url)
        .send()
        .await
        .map_err(|e| format!("请求元数据失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("元数据服务返回异常状态：{e}"))?
        .json()
        .await
        .map_err(|e| format!("解析 authlib-injector 元数据失败：{e}"))?;

    let expected_sha256 = artifact.checksums.sha256.trim().to_ascii_lowercase();
    if expected_sha256.len() != 64 || !expected_sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("服务端返回的 authlib-injector SHA-256 校验和无效".to_string());
    }

    // 如果本地已经是同一 SHA-256，直接复用。
    let jar_path = injector_jar_path(data_dir);
    if jar_path.is_file() {
        if let Ok(local_hash) = sha256_file(&jar_path) {
            if local_hash == expected_sha256 {
                save_metadata(
                    data_dir,
                    &CachedInjectorMetadata {
                        version: artifact.version.clone(),
                        build_number: artifact.build_number,
                        sha256: expected_sha256.clone(),
                        downloaded_at: now_unix_secs(),
                        source_url: artifact.download_url.clone(),
                    },
                )?;
                return Ok(inspect_local_injector(data_dir));
            }
        }
    }

    let mut download_candidates = Vec::new();
    if is_bmclapi_mirror && artifact.download_url.starts_with(OFFICIAL_ORIGIN) {
        let rewritten = artifact
            .download_url
            .replacen(OFFICIAL_ORIGIN, BMCLAPI_MIRROR_PREFIX, 1);
        download_candidates.push(rewritten);
    }
    download_candidates.push(artifact.download_url.clone());

    let mut last_err = String::new();
    for url in download_candidates {
        match download_and_verify_jar(client, &jar_path, &url, &expected_sha256).await {
            Ok(()) => {
                save_metadata(
                    data_dir,
                    &CachedInjectorMetadata {
                        version: artifact.version.clone(),
                        build_number: artifact.build_number,
                        sha256: expected_sha256.clone(),
                        downloaded_at: now_unix_secs(),
                        source_url: url,
                    },
                )?;
                return Ok(inspect_local_injector(data_dir));
            }
            Err(err) => {
                last_err = err;
            }
        }
    }

    Err(last_err)
}

async fn download_and_verify_jar(
    client: &reqwest::Client,
    jar_path: &Path,
    url: &str,
    expected_sha256: &str,
) -> Result<(), String> {
    let bytes = client
        .get(url)
        .send()
        .await
        .map_err(|e| format!("下载 JAR 网络失败：{e}"))?
        .error_for_status()
        .map_err(|e| format!("下载 JAR HTTP 失败：{e}"))?
        .bytes()
        .await
        .map_err(|e| format!("读取 JAR 数据失败：{e}"))?;

    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let actual_sha256 = hex::encode(hasher.finalize());

    if actual_sha256 != expected_sha256 {
        return Err(format!(
            "SHA-256 校验失败（期望 {expected_sha256}，实际 {actual_sha256}）"
        ));
    }

    let tmp_path = jar_path.with_extension("jar.part");
    fs::write(&tmp_path, &bytes).map_err(|e| format!("写入临时 JAR 文件失败：{e}"))?;

    if fs::rename(&tmp_path, jar_path).is_err() {
        if jar_path.exists() {
            let _ = fs::remove_file(jar_path);
        }
        if let Err(e) = fs::rename(&tmp_path, jar_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(format!("落盘 authlib-injector.jar 失败：{e}"));
        }
    }
    Ok(())
}

fn save_metadata(data_dir: &Path, meta: &CachedInjectorMetadata) -> Result<(), String> {
    let path = injector_meta_path(data_dir);
    let content =
        serde_json::to_string_pretty(meta).map_err(|e| format!("序列化元数据失败：{e}"))?;
    fs::write(&path, content).map_err(|e| format!("写入 authlib-injector 元数据失败：{e}"))
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = file.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
