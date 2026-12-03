//! Mojang / Minecraft 官方 Java Runtime 来源（与官方启动器同源元数据）。
//!
//! 现行官方文档与端点参考：
//! - 官方 Java Runtime 总清单（Launcher Meta / Piston Meta）：
//!   `https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json`
//! - 社区规范与组件映射文档：
//!   https://minecraft.wiki/w/Java_Edition_version_manifest
//!   https://github.com/PrismLauncher/meta
//!
//! 运行时组件与 Java 主版本映射：
//! - `jre-legacy`            → Java 8
//! - `java-runtime-alpha`    → Java 16
//! - `java-runtime-gamma`    → Java 17（备选 `java-runtime-beta`）
//! - `java-runtime-delta`    → Java 21
//! - `java-runtime-epsilon`  → Java 25
//!
//! 校验机制：
//! - `all.json` 提供子清单的 `manifest.url`、`manifest.sha1` 与 `manifest.size`；
//! - 子清单 JSON（`files` 映射表）中每个文件均提供官方 `downloads.raw.sha1` 与 `size`，
//!   安装器会逐文件校验 SHA-1，确保完整性。

use std::collections::HashMap;

use async_trait::async_trait;
use serde::Deserialize;
use sha1::{Digest as _, Sha1};

use crate::java_runtime::config::MirrorConfig;
use crate::java_runtime::messages;
use crate::java_runtime::mirror::{resolve_candidate_urls, validate_download_url};
use crate::java_runtime::provider::{JavaProvider, ProviderQueryContext, fetch_json_with_mirrors};
use crate::java_runtime::types::{
    ArchType, ChecksumAlgorithm, ChecksumSpec, InstallStage, JavaBuildPackage, JavaRuntimeError,
    OsType, PackageFormat, PlatformTarget, ProviderDescriptor, RuntimeKind,
};

pub const MOJANG_JAVA_RUNTIME_ALL_JSON: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

pub const MOJANG_DOCS_URL: &str = "https://minecraft.wiki/w/Java_Edition_version_manifest";

pub struct MojangRuntimeProvider;

impl MojangRuntimeProvider {
    pub fn new() -> Self {
        Self
    }

    pub fn platform_key(platform: PlatformTarget) -> Option<&'static str> {
        match (platform.os, platform.arch) {
            (OsType::Windows, ArchType::X64) => Some("windows-x64"),
            (OsType::Windows, ArchType::X86) => Some("windows-x86"),
            (OsType::Windows, ArchType::Arm64) => Some("windows-arm64"),
            (OsType::Linux, ArchType::X64) => Some("linux"),
            (OsType::Linux, ArchType::X86) => Some("linux-i386"),
            (OsType::MacOs, ArchType::X64) => Some("mac-os"),
            (OsType::MacOs, ArchType::Arm64) => Some("mac-os-arm64"),
            _ => None,
        }
    }

    pub fn component_candidates(major_version: u32) -> &'static [&'static str] {
        match major_version {
            8 => &["jre-legacy"],
            16 => &["java-runtime-alpha"],
            17 => &["java-runtime-gamma", "java-runtime-beta"],
            21 => &["java-runtime-delta"],
            25 => &["java-runtime-epsilon"],
            _ => &[],
        }
    }
}

#[derive(Debug, Deserialize)]
struct MojangRuntimeEntry {
    manifest: MojangManifestRef,
    version: MojangVersionMeta,
}

#[derive(Debug, Deserialize)]
struct MojangManifestRef {
    sha1: String,
    size: u64,
    url: String,
}

#[derive(Debug, Deserialize)]
struct MojangVersionMeta {
    name: String,
}

#[derive(Debug, Deserialize)]
pub struct MojangComponentManifest {
    pub files: HashMap<String, MojangManifestFileEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum MojangManifestFileEntry {
    File {
        #[serde(default)]
        executable: bool,
        downloads: MojangFileDownloads,
    },
    Directory {},
    Link {
        target: String,
    },
}

#[derive(Debug, Deserialize)]
pub struct MojangFileDownloads {
    pub raw: Option<MojangFileArtifact>,
    pub lzma: Option<MojangFileArtifact>,
}

#[derive(Debug, Deserialize)]
pub struct MojangFileArtifact {
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[async_trait]
impl JavaProvider for MojangRuntimeProvider {
    fn id(&self) -> &str {
        "mojang"
    }

    fn display_name(&self) -> &str {
        "Mojang 官方 Java Runtime"
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            description:
                "与 Minecraft 官方启动器同源的 Java Runtime 元数据清单（JRE，逐文件 SHA-1 校验）"
                    .to_string(),
            supported_platforms: vec![
                PlatformTarget::windows_x64(),
                PlatformTarget {
                    os: OsType::Linux,
                    arch: ArchType::X64,
                },
                PlatformTarget {
                    os: OsType::MacOs,
                    arch: ArchType::X64,
                },
                PlatformTarget {
                    os: OsType::MacOs,
                    arch: ArchType::Arm64,
                },
            ],
            supported_majors: vec![8, 16, 17, 21, 25],
            documentation_url: MOJANG_DOCS_URL.to_string(),
            default_enabled: true,
            optional: false,
        }
    }

    async fn query_builds(
        &self,
        major_version: u32,
        platform: PlatformTarget,
        client: &reqwest::Client,
        mirrors: &MirrorConfig,
        ctx: &ProviderQueryContext,
    ) -> Result<Vec<JavaBuildPackage>, JavaRuntimeError> {
        let platform_key = Self::platform_key(platform).ok_or_else(|| {
            JavaRuntimeError::with_context(
                self.id(),
                InstallStage::QueryMetadata,
                messages::err_no_matching_build(
                    self.display_name(),
                    major_version,
                    &platform.label(),
                ),
            )
        })?;

        let components = Self::component_candidates(major_version);
        if components.is_empty() {
            return Err(JavaRuntimeError::with_context(
                self.id(),
                InstallStage::QueryMetadata,
                messages::err_no_matching_build(
                    self.display_name(),
                    major_version,
                    &platform.label(),
                ),
            ));
        }

        let endpoint = ctx
            .custom_endpoint
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(MOJANG_JAVA_RUNTIME_ALL_JSON);

        let all_manifest: HashMap<String, HashMap<String, Vec<MojangRuntimeEntry>>> =
            fetch_json_with_mirrors(
                client,
                endpoint,
                self.id(),
                mirrors,
                ctx.allow_local_http_for_tests,
            )
            .await?;

        let platform_map = all_manifest.get(platform_key).ok_or_else(|| {
            JavaRuntimeError::with_context(
                self.id(),
                InstallStage::QueryMetadata,
                messages::err_no_matching_build(
                    self.display_name(),
                    major_version,
                    &platform.label(),
                ),
            )
        })?;

        let mut builds = Vec::new();
        for comp in components {
            let Some(entries) = platform_map.get(*comp) else {
                continue;
            };
            let Some(entry) = entries.first() else {
                continue;
            };

            // 预拉取并校验子清单，计算准确总大小（用于 UI 展示与进度条）
            let total_size = fetch_and_verify_mojang_manifest(
                client,
                &entry.manifest.url,
                &entry.manifest.sha1,
                self.id(),
                mirrors,
                ctx.allow_local_http_for_tests,
            )
            .await
            .map(|m| compute_manifest_total_size(&m))
            .unwrap_or(entry.manifest.size);

            builds.push(JavaBuildPackage {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                supported_platforms: self.descriptor().supported_platforms,
                platform,
                major_version,
                full_version: entry.version.name.clone(),
                release_name: format!("{comp}-{}", entry.version.name),
                runtime_kind: RuntimeKind::Jre,
                download_url: entry.manifest.url.clone(),
                checksum: ChecksumSpec {
                    algorithm: ChecksumAlgorithm::Sha1,
                    value: entry.manifest.sha1.clone(),
                },
                file_size: total_size,
                format: PackageFormat::MojangManifest,
                component: Some((*comp).to_string()),
            });
        }

        if builds.is_empty() {
            return Err(JavaRuntimeError::with_context(
                self.id(),
                InstallStage::QueryMetadata,
                messages::err_no_matching_build(
                    self.display_name(),
                    major_version,
                    &platform.label(),
                ),
            ));
        }

        Ok(builds)
    }
}

pub async fn fetch_and_verify_mojang_manifest(
    client: &reqwest::Client,
    manifest_url: &str,
    expected_sha1: &str,
    provider_id: &str,
    mirrors: &MirrorConfig,
    allow_local_http: bool,
) -> Result<MojangComponentManifest, JavaRuntimeError> {
    let candidates = resolve_candidate_urls(manifest_url, provider_id, mirrors);
    let mut last_err = None;

    for url_str in candidates {
        let parsed = match validate_download_url(
            &url_str,
            provider_id,
            InstallStage::QueryMetadata,
            allow_local_http,
        ) {
            Ok(u) => u,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };

        let resp = match client.get(parsed.as_str()).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = Some(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_network(provider_id, InstallStage::QueryMetadata, &e.to_string()),
                ));
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            last_err = Some(
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_http_status(
                        provider_id,
                        InstallStage::QueryMetadata,
                        status.as_u16(),
                        parsed.as_str(),
                    ),
                )
                .with_http_status(status.as_u16()),
            );
            continue;
        }

        let bytes = match resp.bytes().await {
            Ok(b) => b,
            Err(e) => {
                last_err = Some(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_network(provider_id, InstallStage::QueryMetadata, &e.to_string()),
                ));
                continue;
            }
        };

        // 校验子清单 SHA-1
        let mut hasher = Sha1::new();
        hasher.update(&bytes);
        let actual_sha1 = hex::encode(hasher.finalize());
        if !expected_sha1.is_empty() && !actual_sha1.eq_ignore_ascii_case(expected_sha1) {
            last_err = Some(
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::VerifyingChecksum,
                    messages::err_checksum_mismatch(
                        provider_id,
                        "SHA-1",
                        expected_sha1,
                        &actual_sha1,
                    ),
                )
                .mark_checksum_failed(),
            );
            continue;
        }

        let manifest: MojangComponentManifest = serde_json::from_slice(&bytes).map_err(|e| {
            JavaRuntimeError::with_context(
                provider_id,
                InstallStage::QueryMetadata,
                messages::err_metadata_parse(provider_id, &e.to_string()),
            )
        })?;
        return Ok(manifest);
    }

    Err(last_err.unwrap_or_else(|| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::QueryMetadata,
            messages::err_network(provider_id, InstallStage::QueryMetadata, "拉取子清单失败"),
        )
    }))
}

pub fn compute_manifest_total_size(manifest: &MojangComponentManifest) -> u64 {
    manifest
        .files
        .values()
        .filter_map(|entry| match entry {
            MojangManifestFileEntry::File { downloads, .. } => {
                downloads.raw.as_ref().map(|r| r.size)
            }
            _ => None,
        })
        .sum()
}
