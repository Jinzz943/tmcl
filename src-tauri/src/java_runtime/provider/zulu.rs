//! Azul Zulu OpenJDK / JRE 来源（可选来源，可在配置中按需开关）。
//!
//! 现行官方文档与 API 端点（Azul Metadata API v1）：
//! - Swagger / OpenAPI 官方文档：https://api.azul.com/metadata/v1/docs/swagger
//! - 官方迁移与使用指南：https://docs.azul.com/core/metadata-api-migration.html
//! - 实际使用端点：
//!   1. 列表查询：
//!      `GET https://api.azul.com/metadata/v1/zulu/packages/?java_version={major}&os=windows&arch=x86&hw_bitness=64&java_package_type={jre|jdk}&archive_type=zip&release_status=ga&availability_types=CA&latest=true&javafx_bundled=false`
//!   2. 详情查询（获取官方 SHA-256 与文件大小）：
//!      `GET https://api.azul.com/metadata/v1/zulu/packages/{package_uuid}`
//! - 校验和字段：`sha256_hash`（官方 SHA-256）、`size`（字节数）

use async_trait::async_trait;
use serde::Deserialize;

use crate::java_runtime::config::MirrorConfig;
use crate::java_runtime::messages;
use crate::java_runtime::provider::{JavaProvider, ProviderQueryContext, fetch_json_with_mirrors};
use crate::java_runtime::types::{
    ArchType, ChecksumAlgorithm, ChecksumSpec, InstallStage, JavaBuildPackage, JavaRuntimeError,
    OsType, PackageFormat, PlatformTarget, ProviderDescriptor, RuntimeKind,
};

pub const AZUL_METADATA_API_BASE: &str = "https://api.azul.com/metadata/v1";
pub const AZUL_DOCS_URL: &str = "https://api.azul.com/metadata/v1/docs/swagger";

pub struct AzulZuluProvider;

impl AzulZuluProvider {
    pub fn new() -> Self {
        Self
    }

    fn os_param(os: OsType) -> &'static str {
        match os {
            OsType::Windows => "windows",
            OsType::Linux => "linux",
            OsType::MacOs => "macos",
        }
    }

    /// Azul Metadata API 使用 `arch=x86` + `hw_bitness=64` 表示 x64 架构。
    fn arch_and_bitness(arch: ArchType) -> Option<(&'static str, u32)> {
        match arch {
            ArchType::X64 => Some(("x86", 64)),
            ArchType::X86 => Some(("x86", 32)),
            ArchType::Arm64 => Some(("arm", 64)),
            ArchType::Unknown => None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct AzulPackageSummary {
    package_uuid: String,
    name: String,
    download_url: String,
    #[serde(default)]
    java_version: Vec<u32>,
    #[serde(default)]
    sha256_hash: Option<String>,
    #[serde(default)]
    size: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct AzulPackageDetail {
    download_url: Option<String>,
    sha256_hash: String,
    size: u64,
    #[serde(default)]
    java_version: Vec<u32>,
    #[serde(default)]
    name: Option<String>,
}

#[async_trait]
impl JavaProvider for AzulZuluProvider {
    fn id(&self) -> &str {
        "zulu"
    }

    fn display_name(&self) -> &str {
        "Azul Zulu OpenJDK"
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            description: "Azul Zulu 社区版（CA）构建，通过 Azul Metadata API v1 查询（可选开关，官方 SHA-256 校验，优先 JRE .zip）".to_string(),
            supported_platforms: vec![
                PlatformTarget::windows_x64(),
                PlatformTarget { os: OsType::Linux, arch: ArchType::X64 },
                PlatformTarget { os: OsType::MacOs, arch: ArchType::X64 },
                PlatformTarget { os: OsType::MacOs, arch: ArchType::Arm64 },
            ],
            supported_majors: vec![8, 11, 17, 21, 25],
            documentation_url: AZUL_DOCS_URL.to_string(),
            default_enabled: false,
            optional: true,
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
        let (arch, bitness) = Self::arch_and_bitness(platform.arch).ok_or_else(|| {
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
        let os = Self::os_param(platform.os);
        let archive_type = if platform.os == OsType::Windows {
            "zip"
        } else {
            "tar.gz"
        };

        let base = ctx
            .custom_endpoint
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim_end_matches('/'))
            .unwrap_or(AZUL_METADATA_API_BASE);

        let mut builds = Vec::new();
        // 先查 JRE，若无再查 JDK
        for (pkg_type, kind) in [("jre", RuntimeKind::Jre), ("jdk", RuntimeKind::Jdk)] {
            let list_url = format!(
                "{base}/zulu/packages/?java_version={major_version}&os={os}&arch={arch}&hw_bitness={bitness}&java_package_type={pkg_type}&archive_type={archive_type}&release_status=ga&availability_types=CA&latest=true&javafx_bundled=false"
            );

            let items: Vec<AzulPackageSummary> = match fetch_json_with_mirrors(
                client,
                &list_url,
                self.id(),
                mirrors,
                ctx.allow_local_http_for_tests,
            )
            .await
            {
                Ok(list) => list,
                Err(_) if !builds.is_empty() => continue,
                Err(e) if pkg_type == "jre" => {
                    // JRE 查询失败时尝试 JDK（若 JDK 也失败则返回错误）
                    if let Ok(jdk_list) = fetch_json_with_mirrors::<Vec<AzulPackageSummary>>(
                        client,
                        &format!(
                            "{base}/zulu/packages/?java_version={major_version}&os={os}&arch={arch}&hw_bitness={bitness}&java_package_type=jdk&archive_type={archive_type}&release_status=ga&availability_types=CA&latest=true&javafx_bundled=false"
                        ),
                        self.id(),
                        mirrors,
                        ctx.allow_local_http_for_tests,
                    )
                    .await
                    {
                        if !jdk_list.is_empty() {
                            continue;
                        }
                    }
                    return Err(e);
                }
                Err(e) => return Err(e),
            };

            let Some(first) = items.into_iter().next() else {
                continue;
            };

            // 若列表接口已含 sha256_hash 与 size 则直接使用，否则请求详情端点
            let (sha256_hash, file_size, download_url, java_ver_vec, release_name) =
                if let (Some(hash), Some(sz)) = (first.sha256_hash, first.size) {
                    (hash, sz, first.download_url, first.java_version, first.name)
                } else {
                    let detail_url = format!("{base}/zulu/packages/{}", first.package_uuid);
                    let detail: AzulPackageDetail = fetch_json_with_mirrors(
                        client,
                        &detail_url,
                        self.id(),
                        mirrors,
                        ctx.allow_local_http_for_tests,
                    )
                    .await?;
                    (
                        detail.sha256_hash,
                        detail.size,
                        detail.download_url.unwrap_or(first.download_url),
                        if detail.java_version.is_empty() {
                            first.java_version
                        } else {
                            detail.java_version
                        },
                        detail.name.unwrap_or(first.name),
                    )
                };

            let full_version = if java_ver_vec.is_empty() {
                format!("{major_version}")
            } else {
                java_ver_vec
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(".")
            };

            builds.push(JavaBuildPackage {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                supported_platforms: self.descriptor().supported_platforms,
                platform,
                major_version,
                full_version,
                release_name,
                runtime_kind: kind,
                download_url,
                checksum: ChecksumSpec {
                    algorithm: ChecksumAlgorithm::Sha256,
                    value: sha256_hash,
                },
                file_size,
                format: PackageFormat::ZipArchive,
                component: None,
            });

            // 找到 JRE 即无需强依赖额外 JDK 查询
            if kind == RuntimeKind::Jre {
                break;
            }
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
