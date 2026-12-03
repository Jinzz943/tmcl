//! Eclipse Adoptium (Temurin) Java Runtime 来源。
//!
//! 现行官方文档与 API 端点（Adoptium API v3）：
//! - Swagger / OpenAPI 官方文档：https://api.adoptium.net/swagger-ui
//! - OpenAPI 规范：https://api.adoptium.net/openapi
//! - 实际使用端点：
//!   `GET https://api.adoptium.net/v3/assets/latest/{feature_version}/hotspot?os={os}&architecture={arch}&vendor=eclipse`
//! - 校验和字段：`binary.package.checksum`（官方 SHA-256）与 `binary.package.size`
//! - 策略：优先返回 `.zip` 归档的 `jre` 构建；若该主版本仅提供 `jdk`，则回退使用 `jdk` 构建。

use async_trait::async_trait;
use serde::Deserialize;

use crate::java_runtime::config::MirrorConfig;
use crate::java_runtime::messages;
use crate::java_runtime::provider::{JavaProvider, ProviderQueryContext, fetch_json_with_mirrors};
use crate::java_runtime::types::{
    ArchType, ChecksumAlgorithm, ChecksumSpec, InstallStage, JavaBuildPackage, JavaRuntimeError,
    OsType, PackageFormat, PlatformTarget, ProviderDescriptor, RuntimeKind,
};

pub const ADOPTIUM_API_BASE: &str = "https://api.adoptium.net/v3";
pub const ADOPTIUM_DOCS_URL: &str = "https://api.adoptium.net/swagger-ui";

pub struct AdoptiumTemurinProvider;

impl AdoptiumTemurinProvider {
    pub fn new() -> Self {
        Self
    }

    fn os_param(os: OsType) -> &'static str {
        match os {
            OsType::Windows => "windows",
            OsType::Linux => "linux",
            OsType::MacOs => "mac",
        }
    }

    fn arch_param(arch: ArchType) -> Option<&'static str> {
        match arch {
            ArchType::X64 => Some("x64"),
            ArchType::X86 => Some("x32"),
            ArchType::Arm64 => Some("aarch64"),
            ArchType::Unknown => None,
        }
    }
}

#[derive(Debug, Deserialize)]
struct AdoptiumLatestAsset {
    binary: AdoptiumBinary,
    release_name: String,
    #[serde(default)]
    version: Option<AdoptiumVersionData>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumVersionData {
    openjdk_version: Option<String>,
    semver: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AdoptiumBinary {
    architecture: String,
    image_type: String,
    os: String,
    package: AdoptiumPackage,
}

#[derive(Debug, Deserialize)]
struct AdoptiumPackage {
    name: String,
    link: String,
    checksum: String,
    size: u64,
}

#[async_trait]
impl JavaProvider for AdoptiumTemurinProvider {
    fn id(&self) -> &str {
        "adoptium"
    }

    fn display_name(&self) -> &str {
        "Eclipse Adoptium (Temurin)"
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id().to_string(),
            display_name: self.display_name().to_string(),
            description: "Eclipse Foundation 官方 Temurin OpenJDK/JRE 发行版（API v3，官方 SHA-256 校验，优先 JRE .zip）".to_string(),
            supported_platforms: vec![
                PlatformTarget::windows_x64(),
                PlatformTarget { os: OsType::Linux, arch: ArchType::X64 },
                PlatformTarget { os: OsType::MacOs, arch: ArchType::X64 },
                PlatformTarget { os: OsType::MacOs, arch: ArchType::Arm64 },
            ],
            supported_majors: vec![8, 11, 17, 21, 25],
            documentation_url: ADOPTIUM_DOCS_URL.to_string(),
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
        let arch = Self::arch_param(platform.arch).ok_or_else(|| {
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

        let base = ctx
            .custom_endpoint
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .map(|s| s.trim_end_matches('/'))
            .unwrap_or(ADOPTIUM_API_BASE);

        let url = format!(
            "{base}/assets/latest/{major_version}/hotspot?os={os}&architecture={arch}&vendor=eclipse"
        );

        let assets: Vec<AdoptiumLatestAsset> = fetch_json_with_mirrors(
            client,
            &url,
            self.id(),
            mirrors,
            ctx.allow_local_http_for_tests,
        )
        .await?;

        let mut jre_builds = Vec::new();
        let mut jdk_builds = Vec::new();

        for asset in assets {
            if !asset.binary.os.eq_ignore_ascii_case(os)
                || !asset.binary.architecture.eq_ignore_ascii_case(arch)
            {
                continue;
            }
            // 第一版 Windows 仅接受官方 .zip 归档，拒绝安装包可执行文件
            let pkg_name_lower = asset.binary.package.name.to_ascii_lowercase();
            if platform.os == OsType::Windows && !pkg_name_lower.ends_with(".zip") {
                continue;
            }

            let kind = match asset.binary.image_type.to_ascii_lowercase().as_str() {
                "jre" => RuntimeKind::Jre,
                "jdk" => RuntimeKind::Jdk,
                _ => continue,
            };

            let full_version = asset
                .version
                .as_ref()
                .and_then(|v| v.openjdk_version.clone().or_else(|| v.semver.clone()))
                .unwrap_or_else(|| asset.release_name.clone());

            let build = JavaBuildPackage {
                provider_id: self.id().to_string(),
                provider_name: self.display_name().to_string(),
                supported_platforms: self.descriptor().supported_platforms,
                platform,
                major_version,
                full_version,
                release_name: asset.release_name,
                runtime_kind: kind,
                download_url: asset.binary.package.link,
                checksum: ChecksumSpec {
                    algorithm: ChecksumAlgorithm::Sha256,
                    value: asset.binary.package.checksum,
                },
                file_size: asset.binary.package.size,
                format: PackageFormat::ZipArchive,
                component: None,
            };

            if kind == RuntimeKind::Jre {
                jre_builds.push(build);
            } else {
                jdk_builds.push(build);
            }
        }

        // Minecraft 启动优先使用 JRE，仅当无 JRE 时使用 JDK
        let mut combined = jre_builds;
        combined.extend(jdk_builds);

        if combined.is_empty() {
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

        Ok(combined)
    }
}
