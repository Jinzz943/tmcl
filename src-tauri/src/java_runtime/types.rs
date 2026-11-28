use serde::{Deserialize, Serialize};
use thiserror::Error;

/// 目标操作系统枚举（第一版核心保证 Windows x64，结构预留跨平台扩展）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OsType {
    Windows,
    Linux,
    MacOs,
}

impl OsType {
    pub fn current() -> Self {
        if cfg!(target_os = "windows") {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::MacOs
        } else {
            Self::Linux
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::Linux => "linux",
            Self::MacOs => "macos",
        }
    }
}

/// CPU 架构类型。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArchType {
    X64,
    X86,
    Arm64,
    #[default]
    Unknown,
}

impl ArchType {
    pub fn current() -> Self {
        match std::env::consts::ARCH {
            "x86_64" => Self::X64,
            "x86" => Self::X86,
            "aarch64" => Self::Arm64,
            _ => Self::Unknown,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::X64 => "x64",
            Self::X86 => "x86",
            Self::Arm64 => "arm64",
            Self::Unknown => "unknown",
        }
    }

    pub fn is_64bit(&self) -> bool {
        matches!(self, Self::X64 | Self::Arm64)
    }
}

/// 操作系统 + 架构组合。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlatformTarget {
    pub os: OsType,
    pub arch: ArchType,
}

impl PlatformTarget {
    pub fn windows_x64() -> Self {
        Self {
            os: OsType::Windows,
            arch: ArchType::X64,
        }
    }

    pub fn current() -> Self {
        Self {
            os: OsType::current(),
            arch: ArchType::current(),
        }
    }

    pub fn label(&self) -> String {
        format!("{}-{}", self.os.as_str(), self.arch.as_str())
    }
}

/// 运行时类型：JRE / JDK / 未知。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RuntimeKind {
    Jre,
    Jdk,
    Unknown,
}

/// 运行时来源分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RuntimeOrigin {
    /// 启动器托管下载并安装的运行时（可卸载）
    Managed,
    /// 通过 JAVA_HOME 或 PATH 环境变量发现（不可卸载）
    LocalEnv,
    /// 通过扫描常见安装目录发现（不可卸载）
    LocalScan,
    /// 用户手动指定路径（仅可从列表移除，严禁删除磁盘文件）
    Manual,
}

/// 探测验证状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerificationStatus {
    Verified,
    Unverified,
}

/// 校验和算法。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChecksumAlgorithm {
    Sha256,
    Sha1,
}

impl ChecksumAlgorithm {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Sha256 => "SHA-256",
            Self::Sha1 => "SHA-1",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChecksumSpec {
    pub algorithm: ChecksumAlgorithm,
    pub value: String,
}

/// 远程构建包下载格式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PackageFormat {
    /// 官方 .zip 归档包（Eclipse Adoptium / Azul Zulu 等）
    ZipArchive,
    /// Mojang 官方单文件清单（manifest.json 包含逐文件下载与 SHA-1 校验信息）
    MojangManifest,
}

/// Provider 描述信息（面向 UI 与配置）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDescriptor {
    pub id: String,
    pub display_name: String,
    pub description: String,
    pub supported_platforms: Vec<PlatformTarget>,
    pub supported_majors: Vec<u32>,
    pub documentation_url: String,
    pub default_enabled: bool,
    pub optional: bool,
}

/// 单个可下载的 Java 构建描述。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaBuildPackage {
    pub provider_id: String,
    pub provider_name: String,
    pub supported_platforms: Vec<PlatformTarget>,
    pub platform: PlatformTarget,
    pub major_version: u32,
    pub full_version: String,
    pub release_name: String,
    pub runtime_kind: RuntimeKind,
    pub download_url: String,
    pub checksum: ChecksumSpec,
    pub file_size: u64,
    pub format: PackageFormat,
    /// 若为 MojangManifest，则保存组件名（如 jre-legacy / java-runtime-gamma / java-runtime-delta）
    pub component: Option<String>,
}

/// 本地已发现 / 已托管 / 手动指定的 Java 运行时条目。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntimeEntry {
    /// 稳定标识：托管运行时为目录名/托管 ID；其他为基于规范化路径生成的稳定 ID
    pub id: String,
    /// 规范化后的 java.exe 可执行文件绝对路径
    pub path: String,
    /// Java Home 目录（若可识别）
    pub home_dir: Option<String>,
    /// 主版本号（例如 8、17、21）
    pub major_version: Option<u32>,
    /// 完整版本字符串（例如 21.0.3+9-LTS 或 1.8.0_382）
    pub full_version: String,
    /// 发行商（如 Microsoft / Eclipse Adoptium / Azul Systems, Inc. / Oracle）
    pub vendor: String,
    /// 架构
    pub arch: ArchType,
    /// 是否 64 位
    pub is_64bit: bool,
    /// JRE 或 JDK
    pub runtime_kind: RuntimeKind,
    /// 发现来源分类
    pub origin: RuntimeOrigin,
    /// 详细来源标签（例如 "JAVA_HOME"、"PATH"、"本地目录(Zulu)"、"托管(adoptium)"、"手动指定"）
    pub source_detail: String,
    /// 若为托管运行时，记录下载它的 Provider ID
    pub provider_id: Option<String>,
    /// 是否通过可执行与版本探测验证；Unverified 绝不会被自动选中
    pub verification_status: VerificationStatus,
    /// 验证失败时的可读原因
    pub verification_error: Option<String>,
    /// 是否由本启动器托管安装（仅 true 时允许卸载）
    pub is_managed: bool,
    /// 是否为当前全局默认 Java
    pub is_default: bool,
    /// 托管安装时间（Unix 秒）
    pub installed_at: Option<u64>,
}

/// 安装阶段（用于进度事件与结构化错误）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallStage {
    QueryMetadata,
    Downloading,
    VerifyingChecksum,
    Extracting,
    PostInstallProbe,
    Finalizing,
    Completed,
    Cancelled,
}

/// 下载与安装进度事件（可推送到 Tauri 前端）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadProgressEvent {
    pub task_id: String,
    pub major_version: u32,
    pub provider_id: String,
    pub provider_name: String,
    pub stage: InstallStage,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub percent: f32,
    pub message: String,
}

/// 结构化 Java 运行时错误（包含来源、失败阶段、HTTP 状态或校验失败原因，错误信息面向简体中文用户可读）。
#[derive(Debug, Error, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[error("{message}")]
pub struct JavaRuntimeError {
    pub provider_id: Option<String>,
    pub stage: Option<InstallStage>,
    pub http_status: Option<u16>,
    pub checksum_failed: bool,
    pub cancelled: bool,
    pub message: String,
}

impl JavaRuntimeError {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            provider_id: None,
            stage: None,
            http_status: None,
            checksum_failed: false,
            cancelled: false,
            message: message.into(),
        }
    }

    pub fn with_context(
        provider_id: impl Into<String>,
        stage: InstallStage,
        message: impl Into<String>,
    ) -> Self {
        Self {
            provider_id: Some(provider_id.into()),
            stage: Some(stage),
            http_status: None,
            checksum_failed: false,
            cancelled: false,
            message: message.into(),
        }
    }

    pub fn with_http_status(mut self, status: u16) -> Self {
        self.http_status = Some(status);
        self
    }

    pub fn mark_checksum_failed(mut self) -> Self {
        self.checksum_failed = true;
        self
    }

    pub fn mark_cancelled(mut self) -> Self {
        self.cancelled = true;
        self
    }
}

/// Minecraft 版本与 Java 主版本的匹配结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VersionMatchResult {
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub recommended_major: u32,
    pub compatible_majors: Vec<u32>,
    pub rule_id: String,
    pub rule_description: String,
    pub reference_source: String,
}

/// 解析某个游戏/实例应使用的 Java 运行时的请求参数。
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaResolveRequest {
    pub minecraft_version: String,
    pub loader: Option<String>,
    pub instance_id: Option<String>,
    /// 用户显式强制指定某主版本（优先级高于版本规则与全局默认）
    pub forced_major: Option<u32>,
    /// 用户显式强制指定某具体 java.exe 路径（最高优先级）
    pub forced_path: Option<String>,
    /// 可选：跳过自动下载（即使全局开启了自动下载），用于仅预览解析结果
    pub dry_run: Option<bool>,
}

/// 解析结果来源说明。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ResolutionSource {
    ForcedPath,
    ForcedMajorReused,
    ForcedMajorDownloaded,
    InstanceOverride,
    GlobalDefault,
    LocalReused,
    AutoDownloaded,
}

/// 最终为实例解析出的 Java 运行时结果。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedJavaResult {
    pub runtime: JavaRuntimeEntry,
    pub required_major: u32,
    pub compatible_majors: Vec<u32>,
    pub resolution_source: ResolutionSource,
    pub matched_rule: Option<VersionMatchResult>,
    pub summary: String,
}
