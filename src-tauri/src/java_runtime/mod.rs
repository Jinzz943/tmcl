//! TMCL Minecraft 启动器 Java / JRE 多版本运行时管理模块。
//!
//! ## 核心能力
//! 1. **多版本并存**：Java 8、17、21（及 25）独立隔离存放在启动器托管目录中，互不干扰。
//! 2. **本地发现与探测**：自动扫描 `JAVA_HOME`、`PATH`、常见发行商安装目录、托管目录与手动路径，
//!    通过 `java -XshowSettings:properties -version` 识别版本、发行商、架构及 64 位属性并去重；
//!    未通过验证的路径标记为 `Unverified`，绝不自动选用。
//! 3. **可插拔 Provider 架构**：
//!    - `mojang`：Mojang 官方 Java Runtime 清单（`https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json`）
//!    - `adoptium`：Eclipse Adoptium Temurin API v3（`https://api.adoptium.net/swagger-ui`）
//!    - `zulu`：Azul Zulu Metadata API v1（可选开关，`https://api.azul.com/metadata/v1/docs/swagger`）
//!    新增来源只需实现 `JavaProvider` 并注册到 `ProviderRegistry`，无需修改调用方核心流程。
//! 4. **镜像加速层**：通过 `MirrorConfig`（前缀替换或镜像根模板）为任意来源提供下载加速或失败回退，
//!    不写死特定镜像商。
//! 5. **版本匹配与复用**：内置依据 Mojang 官方与主流加载器要求整理的默认规则表（可配置），
//!    优先复用已有兼容 64 位运行时，缺失且开启自动下载时按来源优先级下载并自动回退。
//! 6. **安全与卸载保护**：强制 HTTPS、SHA-256/SHA-1 校验和验证（失败即删临时文件）、ZIP 路径穿越防御、
//!    卸载仅允许删除带 `.tmcl-managed-runtime.json` 标记且位于托管目录内的运行时。

pub mod config;
pub mod installer;
pub mod manager;
pub mod messages;
pub mod mirror;
pub mod probe;
pub mod provider;
pub mod types;
pub mod version_match;

#[cfg(test)]
mod tests;

pub use config::{
    example_mirror_rules, InstanceJavaOverride, InstanceJavaOverrideStore, JavaRuntimeConfig,
    JavaSelectionRef, MirrorConfig, MirrorMode, MirrorRule, ProviderConfig,
};
pub use installer::{CancelToken, ProgressCallback, RuntimeVerifier, SystemJavaVerifier};
pub use manager::JavaRuntimeManager;
pub use provider::{JavaProvider, ProviderQueryContext, ProviderRegistry};
pub use types::{
    ArchType, ChecksumAlgorithm, ChecksumSpec, DownloadProgressEvent, InstallStage,
    JavaBuildPackage, JavaResolveRequest, JavaRuntimeEntry, JavaRuntimeError, OsType,
    PackageFormat, PlatformTarget, ProviderDescriptor, ResolutionSource, ResolvedJavaResult,
    RuntimeKind, RuntimeOrigin, VerificationStatus, VersionMatchResult,
};
pub use version_match::{default_version_rules, match_minecraft_version, MinecraftJavaRule};
