//! 客户端下载源。
//!
//! 官方源使用 Mojang 现行地址。镜像源使用 BMCLAPI（`https://bmclapi2.bangbang93.com`），
//! 按启动器通用的主机替换规则把官方 URL 改写到镜像，失败后可以回退官方源。
//! 镜像没有覆盖的地址仍使用原始 HTTPS 链接。

use serde::{Deserialize, Serialize};

pub const OFFICIAL_VERSION_MANIFEST: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";

pub const BMCLAPI_ROOT: &str = "https://bmclapi2.bangbang93.com";

pub const ASSET_HOST: &str = "https://resources.download.minecraft.net";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DownloadProviderKind {
    Official,
    Bmclapi,
}

impl Default for DownloadProviderKind {
    fn default() -> Self {
        Self::Official
    }
}

impl DownloadProviderKind {
    pub fn id(self) -> &'static str {
        match self {
            Self::Official => "official",
            Self::Bmclapi => "bmclapi",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Official => "官方源",
            Self::Bmclapi => "BMCLAPI 镜像",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientDownloadConfig {
    #[serde(default)]
    pub provider: DownloadProviderKind,
    /// 镜像请求失败后是否改用官方 URL。官方源模式下忽略该开关。
    #[serde(default = "default_true")]
    pub fallback_to_official: bool,
}

fn default_true() -> bool {
    true
}

impl Default for ClientDownloadConfig {
    fn default() -> Self {
        Self {
            provider: DownloadProviderKind::Official,
            fallback_to_official: true,
        }
    }
}

impl ClientDownloadConfig {
    pub fn official() -> Self {
        Self::default()
    }
}

/// 按当前下载源给出一个文件的请求顺序。结果至少包含一个地址。
pub fn candidate_urls(raw_url: &str, config: &ClientDownloadConfig) -> Vec<String> {
    let official = to_official_url(raw_url.trim());
    if official.is_empty() {
        return Vec::new();
    }

    match config.provider {
        DownloadProviderKind::Official => vec![official],
        DownloadProviderKind::Bmclapi => {
            let mut urls = Vec::new();
            if let Some(mirror) = to_mirror_url(&official) {
                if mirror != official {
                    urls.push(mirror);
                }
            }
            let include_official = config.fallback_to_official || urls.is_empty();
            if include_official && !urls.iter().any(|url| url == &official) {
                urls.push(official.clone());
            }
            if urls.is_empty() {
                urls.push(official);
            }
            urls
        }
    }
}

/// 把已知的 Mojang / BMCLAPI 地址规范化为官方 URL。
pub fn to_official_url(url: &str) -> String {
    let normalized = upgrade_known_http(url);
    if let Some(rest) = strip_prefix_boundary(&normalized, &format!("{BMCLAPI_ROOT}/maven")) {
        return format!("https://libraries.minecraft.net{rest}");
    }
    if let Some(rest) = strip_prefix_boundary(&normalized, &format!("{BMCLAPI_ROOT}/assets")) {
        return format!("{ASSET_HOST}{rest}");
    }
    if let Some(rest) = strip_prefix_boundary(&normalized, BMCLAPI_ROOT) {
        if rest.starts_with("/v1/objects/") {
            return format!("https://piston-data.mojang.com{rest}");
        }
        return format!("https://piston-meta.mojang.com{rest}");
    }
    normalized
}

/// 把官方地址改写为 BMCLAPI。无法识别的主机返回 `None`。
pub fn to_mirror_url(url: &str) -> Option<String> {
    let official = to_official_url(url);
    for &(official_prefix, mirror_prefix) in mirror_rules() {
        if let Some(rest) = strip_prefix_boundary(&official, official_prefix) {
            return Some(format!("{mirror_prefix}{rest}"));
        }
    }
    None
}

fn mirror_rules() -> &'static [(&'static str, &'static str)] {
    &[
        (
            "https://libraries.minecraft.net",
            "https://bmclapi2.bangbang93.com/maven",
        ),
        (ASSET_HOST, "https://bmclapi2.bangbang93.com/assets"),
        ("https://piston-data.mojang.com", BMCLAPI_ROOT),
        ("https://piston-meta.mojang.com", BMCLAPI_ROOT),
        ("https://launchermeta.mojang.com", BMCLAPI_ROOT),
        ("https://launcher.mojang.com", BMCLAPI_ROOT),
    ]
}

fn upgrade_known_http(url: &str) -> String {
    const HOSTS: &[&str] = &[
        "launchermeta.mojang.com",
        "launcher.mojang.com",
        "piston-meta.mojang.com",
        "piston-data.mojang.com",
        "libraries.minecraft.net",
        "resources.download.minecraft.net",
    ];
    let Some(rest) = url.strip_prefix("http://") else {
        return url.to_string();
    };
    let host = rest.split('/').next().unwrap_or("");
    if HOSTS.contains(&host) {
        format!("https://{rest}")
    } else {
        url.to_string()
    }
}

/// 前缀必须结束在主机边界，避免 `piston-meta.mojang.com.evil` 被误判。
fn strip_prefix_boundary(url: &str, prefix: &str) -> Option<String> {
    let rest = url.strip_prefix(prefix)?;
    if rest.is_empty() || rest.starts_with('/') {
        Some(rest.to_string())
    } else {
        None
    }
}

pub fn asset_object_url(asset_base: &str, hash: &str) -> Result<String, String> {
    let Some(prefix) = hash.get(..2) else {
        return Err(format!("资源哈希无效：{hash}"));
    };
    Ok(format!(
        "{}/{prefix}/{hash}",
        asset_base.trim_end_matches('/')
    ))
}
