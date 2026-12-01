//! 镜像下载加速层。
//!
//! 镜像不是独立的 Java 发行版，而是官方来源（Mojang / Eclipse Adoptium / Azul Zulu 等）的
//! URL 加速与回退层：
//! - 支持按前缀替换（`match_prefix` → `replace_prefix`）
//! - 支持镜像根地址模板（`mirror_root` 支持 `{url}`、`{host}`、`{path}`）
//! - 支持两种策略：`FallbackOnly`（官方优先，失败后走镜像）与 `PreferMirror`（镜像优先，失败后回退官方）
//! - 严格校验 HTTPS，防止明文 HTTP 劫持。

use url::Url;

use crate::java_runtime::config::{MirrorConfig, MirrorMode, MirrorRule};
use crate::java_runtime::messages;
use crate::java_runtime::types::{InstallStage, JavaRuntimeError};

/// 解析某个官方 URL 在当前镜像配置下的候选请求顺序（已去重）。
pub fn resolve_candidate_urls(
    official_url: &str,
    provider_id: &str,
    mirror_config: &MirrorConfig,
) -> Vec<String> {
    if !mirror_config.enabled || mirror_config.rules.is_empty() {
        return vec![official_url.to_string()];
    }

    let mut mirrored = Vec::new();
    for rule in &mirror_config.rules {
        if !rule.enabled {
            continue;
        }
        if !rule.provider_ids.is_empty()
            && !rule
                .provider_ids
                .iter()
                .any(|id| id.eq_ignore_ascii_case(provider_id))
        {
            continue;
        }
        if let Some(rewritten) = apply_mirror_rule(official_url, rule) {
            if rewritten != official_url && !mirrored.contains(&rewritten) {
                mirrored.push(rewritten);
            }
        }
    }

    let mut result = Vec::with_capacity(mirrored.len() + 1);
    match mirror_config.mode {
        MirrorMode::FallbackOnly => {
            result.push(official_url.to_string());
            result.extend(mirrored);
        }
        MirrorMode::PreferMirror => {
            result.extend(mirrored);
            result.push(official_url.to_string());
        }
    }
    result
}

/// 将单条镜像规则应用到官方 URL。
pub fn apply_mirror_rule(official_url: &str, rule: &MirrorRule) -> Option<String> {
    let prefix = rule.match_prefix.trim();
    if prefix.is_empty() || !official_url.starts_with(prefix) {
        return None;
    }

    if let Some(replace_prefix) = &rule.replace_prefix {
        let trimmed = replace_prefix.trim();
        if !trimmed.is_empty() {
            let suffix = &official_url[prefix.len()..];
            return Some(format!("{trimmed}{suffix}"));
        }
    }

    if let Some(mirror_root) = &rule.mirror_root {
        let root = mirror_root.trim();
        if root.is_empty() {
            return None;
        }
        let parsed = Url::parse(official_url).ok()?;
        let host = parsed.host_str().unwrap_or_default();
        let path_with_query = match parsed.query() {
            Some(q) => format!("{}?{}", parsed.path().trim_start_matches('/'), q),
            None => parsed.path().trim_start_matches('/').to_string(),
        };

        if root.contains("{url}") || root.contains("{host}") || root.contains("{path}") {
            let expanded = root
                .replace("{url}", official_url)
                .replace("{host}", host)
                .replace("{path}", &path_with_query);
            return Some(expanded);
        }

        let clean_root = root.trim_end_matches('/');
        return Some(format!("{clean_root}/{path_with_query}"));
    }

    None
}

/// 强制校验下载链接为 HTTPS。
/// `allow_local_http` 仅用于单测/集成测试中的本地 Mock HTTP Server，生产路径恒为 `false`。
pub fn validate_download_url(
    url_str: &str,
    provider_id: &str,
    stage: InstallStage,
    allow_local_http: bool,
) -> Result<Url, JavaRuntimeError> {
    let parsed = Url::parse(url_str).map_err(|e| {
        JavaRuntimeError::with_context(
            provider_id,
            stage,
            format!("无效的下载地址「{url_str}」：{e}"),
        )
    })?;

    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_local_http && is_loopback_host(&parsed) => Ok(parsed),
        _ => Err(JavaRuntimeError::with_context(
            provider_id,
            stage,
            messages::err_https_required(url_str),
        )),
    }
}

fn is_loopback_host(url: &Url) -> bool {
    matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]"))
}
