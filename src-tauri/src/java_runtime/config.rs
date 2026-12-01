use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::java_runtime::version_match::{default_version_rules, MinecraftJavaRule};

pub const CONFIG_FILE_NAME: &str = "java_runtime_config.json";
pub const MANAGED_MARKER_FILE: &str = ".tmcl-managed-runtime.json";

/// 单个 Provider 的启用状态与优先级配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub enabled: bool,
    /// 数值越小优先级越高
    pub priority: u32,
    /// 可选：覆写该 Provider 的默认元数据端点（用于自建镜像或 Mojang 更换 hash 时热更新）
    pub custom_endpoint: Option<String>,
}

/// 镜像调度策略（镜像是官方来源的下载加速层，而非独立发行版）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MirrorMode {
    /// 先请求官方源，失败后再自动回退到匹配的镜像规则
    FallbackOnly,
    /// 优先走匹配的镜像加速地址，镜像失败后再回退到官方源
    PreferMirror,
}

impl Default for MirrorMode {
    fn default() -> Self {
        Self::FallbackOnly
    }
}

/// 镜像 URL 替换规则：支持「前缀替换」或「镜像根地址模板」。
///
/// 示例 1（前缀替换）：
/// ```json
/// {
///   "name": "Mojang 清单与资源加速（示例）",
///   "enabled": false,
///   "providerIds": ["mojang"],
///   "matchPrefix": "https://launchermeta.mojang.com",
///   "replacePrefix": "https://mirror.example.com/mojang-meta",
///   "mirrorRoot": null
/// }
/// ```
///
/// 示例 2（镜像根地址模板，支持 `{url}`、`{host}`、`{path}` 占位符）：
/// ```json
/// {
///   "name": "Adoptium GitHub Release 加速（示例）",
///   "enabled": false,
///   "providerIds": ["adoptium"],
///   "matchPrefix": "https://github.com/adoptium/",
///   "replacePrefix": null,
///   "mirrorRoot": "https://mirror.example.com/github/{path}"
/// }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorRule {
    pub name: String,
    pub enabled: bool,
    /// 留空表示对所有 Provider 生效；非空则仅匹配指定 provider_id
    #[serde(default)]
    pub provider_ids: Vec<String>,
    /// 匹配官方 URL 的前缀（例如 `https://github.com/adoptium/` 或 `https://piston-data.mojang.com`）
    pub match_prefix: String,
    /// 直接替换 `match_prefix` 的目标前缀
    pub replace_prefix: Option<String>,
    /// 或使用镜像根地址模板（支持 `{url}`、`{host}`、`{path}`，若未含占位符则按 `<mirror_root>/<path>` 拼接）
    pub mirror_root: Option<String>,
}

/// 镜像层总配置。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MirrorConfig {
    pub enabled: bool,
    #[serde(default)]
    pub mode: MirrorMode,
    #[serde(default)]
    pub rules: Vec<MirrorRule>,
}

impl Default for MirrorConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: MirrorMode::FallbackOnly,
            rules: Vec::new(),
        }
    }
}

/// Java 运行时引用：可指向托管运行时 ID，也可指向用户手动指定的 java.exe 路径。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "camelCase")]
pub enum JavaSelectionRef {
    ManagedId(String),
    ManualPath(String),
}

/// 按实例覆盖的 Java 配置（预留结构，可供实例系统直接集成）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstanceJavaOverride {
    /// true 表示忽略覆盖，沿用全局/自动匹配策略
    #[serde(default)]
    pub use_global_default: bool,
    /// 指定具体托管 ID 或手动 java.exe 路径
    pub selection: Option<JavaSelectionRef>,
    /// 或仅强制指定 Java 主版本（如 8 / 17 / 21）
    pub forced_major: Option<u32>,
}

impl Default for InstanceJavaOverride {
    fn default() -> Self {
        Self {
            use_global_default: true,
            selection: None,
            forced_major: None,
        }
    }
}

/// 预留给未来完整实例系统的覆写存储接口，解耦实例配置持久化方式。
pub trait InstanceJavaOverrideStore: Send + Sync {
    fn get_override(&self, instance_id: &str) -> Option<InstanceJavaOverride>;
    fn set_override(
        &mut self,
        instance_id: String,
        override_cfg: Option<InstanceJavaOverride>,
    ) -> Result<(), String>;
}

/// 启动器托管运行时的目录标记文件（位于 `<managed_install_dir>/<runtime_id>/.tmcl-managed-runtime.json`）。
/// 卸载操作会严格校验此标记与托管目录边界，绝不会删除系统或手动指定的 Java。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManagedRuntimeMarker {
    pub id: String,
    pub provider_id: String,
    pub provider_name: String,
    pub major_version: u32,
    pub full_version: String,
    pub release_name: String,
    pub arch: String,
    pub java_relative_path: String,
    pub checksum_algorithm: String,
    pub checksum_value: String,
    pub installed_at: u64,
}

/// Java 运行时模块总配置（持久化在 `<data_dir>/java_runtime_config.json`）。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JavaRuntimeConfig {
    /// 来源启用列表与优先级
    pub providers: Vec<ProviderConfig>,
    /// 镜像加速配置
    #[serde(default)]
    pub mirror: MirrorConfig,
    /// 没有兼容 Java 时是否自动按优先级下载
    pub auto_download: bool,
    /// 全局默认 Java（托管运行时 ID 或手动路径；None 表示按规则自动选择）
    pub global_default: Option<JavaSelectionRef>,
    /// 按实例覆盖的预留结构（key = instance_id）
    #[serde(default)]
    pub instance_overrides: HashMap<String, InstanceJavaOverride>,
    /// 托管安装目录（用户可自定义，默认 `<data_dir>/runtimes`）
    pub managed_install_dir: String,
    /// 用户手动添加的 java.exe 路径列表（仅记录，卸载时绝不删除磁盘文件）
    #[serde(default)]
    pub manual_paths: Vec<String>,
    /// Minecraft 版本 → Java 主版本映射规则表（可配置）
    #[serde(default = "default_version_rules")]
    pub version_rules: Vec<MinecraftJavaRule>,
}

impl JavaRuntimeConfig {
    pub fn default_for_data_dir(data_dir: &Path) -> Self {
        let managed_install_dir = data_dir
            .join("runtimes")
            .to_string_lossy()
            .to_string();

        Self {
            providers: vec![
                ProviderConfig {
                    id: "mojang".to_string(),
                    enabled: true,
                    priority: 1,
                    custom_endpoint: None,
                },
                ProviderConfig {
                    id: "adoptium".to_string(),
                    enabled: true,
                    priority: 2,
                    custom_endpoint: None,
                },
                ProviderConfig {
                    id: "zulu".to_string(),
                    enabled: false,
                    priority: 3,
                    custom_endpoint: None,
                },
            ],
            mirror: MirrorConfig::default(),
            auto_download: true,
            global_default: None,
            instance_overrides: HashMap::new(),
            managed_install_dir,
            manual_paths: Vec::new(),
            version_rules: default_version_rules(),
        }
    }

    pub fn managed_dir_path(&self) -> PathBuf {
        PathBuf::from(&self.managed_install_dir)
    }

    /// 按 priority 升序返回所有已启用的 ProviderConfig。
    pub fn enabled_providers_sorted(&self) -> Vec<ProviderConfig> {
        let mut enabled: Vec<ProviderConfig> = self
            .providers
            .iter()
            .filter(|p| p.enabled)
            .cloned()
            .collect();
        enabled.sort_by_key(|p| p.priority);
        enabled
    }

    pub fn load_or_default(data_dir: &Path) -> Self {
        let path = config_file_path(data_dir);
        let Ok(raw) = fs::read_to_string(&path) else {
            return Self::default_for_data_dir(data_dir);
        };
        let mut cfg: Self = match serde_json::from_str(&raw) {
            Ok(parsed) => parsed,
            Err(_) => return Self::default_for_data_dir(data_dir),
        };
        if cfg.managed_install_dir.trim().is_empty() {
            cfg.managed_install_dir = data_dir.join("runtimes").to_string_lossy().to_string();
        }
        if cfg.version_rules.is_empty() {
            cfg.version_rules = default_version_rules();
        }
        cfg
    }

    pub fn save(&self, data_dir: &Path) -> Result<(), String> {
        fs::create_dir_all(data_dir).map_err(|e| format!("无法创建配置目录：{e}"))?;
        let path = config_file_path(data_dir);
        let content =
            serde_json::to_string_pretty(self).map_err(|e| format!("序列化 Java 配置失败：{e}"))?;
        fs::write(&path, content).map_err(|e| format!("写入 Java 配置文件失败：{e}"))
    }
}

pub fn config_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(CONFIG_FILE_NAME)
}

impl InstanceJavaOverrideStore for JavaRuntimeConfig {
    fn get_override(&self, instance_id: &str) -> Option<InstanceJavaOverride> {
        self.instance_overrides.get(instance_id).cloned()
    }

    fn set_override(
        &mut self,
        instance_id: String,
        override_cfg: Option<InstanceJavaOverride>,
    ) -> Result<(), String> {
        match override_cfg {
            Some(cfg) => {
                self.instance_overrides.insert(instance_id, cfg);
            }
            None => {
                self.instance_overrides.remove(&instance_id);
            }
        }
        Ok(())
    }
}

/// 生成供文档与 UI 参考的镜像配置示例（默认未启用，用户可填入实际镜像站地址）。
pub fn example_mirror_rules() -> Vec<MirrorRule> {
    vec![
        MirrorRule {
            name: "Mojang 元数据镜像示例（前缀替换）".to_string(),
            enabled: false,
            provider_ids: vec!["mojang".to_string()],
            match_prefix: "https://launchermeta.mojang.com".to_string(),
            replace_prefix: Some("https://your-mirror.example.com/mojang-meta".to_string()),
            mirror_root: None,
        },
        MirrorRule {
            name: "Mojang 运行时文件镜像示例（前缀替换）".to_string(),
            enabled: false,
            provider_ids: vec!["mojang".to_string()],
            match_prefix: "https://piston-data.mojang.com".to_string(),
            replace_prefix: Some("https://your-mirror.example.com/piston-data".to_string()),
            mirror_root: None,
        },
        MirrorRule {
            name: "Adoptium / GitHub Releases 加速示例（镜像根模板）".to_string(),
            enabled: false,
            provider_ids: vec!["adoptium".to_string()],
            match_prefix: "https://github.com/adoptium/".to_string(),
            replace_prefix: None,
            mirror_root: Some("https://your-mirror.example.com/github/{path}".to_string()),
        },
        MirrorRule {
            name: "Azul Zulu CDN 加速示例（镜像根模板）".to_string(),
            enabled: false,
            provider_ids: vec!["zulu".to_string()],
            match_prefix: "https://cdn.azul.com/zulu/".to_string(),
            replace_prefix: None,
            mirror_root: Some("https://your-mirror.example.com/azul/{path}".to_string()),
        },
    ]
}
