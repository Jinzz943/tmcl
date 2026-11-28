//! Minecraft 版本 → Java 主版本匹配规则引擎。
//!
//! 默认规则依据（均核对自 Mojang 官方版本清单与主流加载器要求）：
//! 1. **Minecraft <= 1.16.5（含 1.12.2 / 1.8.9 / 1.7.10）→ Java 8**
//!    - 来源：Mojang Piston Meta（`javaVersion.component = "jre-legacy"`, `majorVersion = 8`）
//!    - 说明：老版本 Forge（如 1.12.2 / 1.7.10）强依赖 Java 8，高版本 Java 会导致类加载崩溃。
//! 2. **Minecraft 1.17 – 1.17.1（含快照 21w19a – 21w43a）→ 推荐 Java 17（兼容 16、17）**
//!    - 来源：Mojang Piston Meta（`1.17` 最初要求 Java 16 `java-runtime-alpha`）；
//!      Minecraft Wiki 与 Fabric / Forge 文档指出 Java 17 LTS 向下兼容 1.17 且为长期支持版本，
//!      若本机已有 Java 16 或 17 均可直接复用，自动下载优先使用 17 LTS。
//! 3. **Minecraft 1.18 – 1.20.4（含快照 21w44a – 24w13a）→ Java 17**
//!    - 来源：Mojang 官方 1.18 发布说明与 Piston Meta（`java-runtime-gamma`, `majorVersion = 17`），
//!      以及 Fabric / Forge / NeoForge 1.18–1.20.4 运行要求。
//! 4. **Minecraft 1.20.5 – 1.21.x（含快照 24w14a 及后续 1.21 周期快照）→ Java 21（需 64 位）**
//!    - 来源：Mojang 官方 1.20.5 / 24w14a 更新公告与 Piston Meta（`java-runtime-delta`, `majorVersion = 21`），
//!      以及 Fabric / Forge / NeoForge 1.20.5+ 要求。
//! 5. **Minecraft 26.1+（2026 年起的新版本号体系）→ Java 25**
//!    - 来源：Mojang 官方 2026 版本更新公告与 Piston Meta（`java-runtime-epsilon`, `majorVersion = 25`）。
//!
//! 所有规则均保存在配置文件 `java_runtime_config.json` 的 `versionRules` 中，支持用户按需修改或新增。

use serde::{Deserialize, Serialize};

use crate::java_runtime::types::VersionMatchResult;

/// 单条可配置的 Minecraft → Java 映射规则。
/// 规则按数组顺序从上到下匹配，命中第一条即返回。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MinecraftJavaRule {
    pub id: String,
    pub description: String,
    /// 可选：仅针对特定加载器生效（如 ["forge"]），留空表示适用所有加载器
    #[serde(default)]
    pub loaders: Vec<String>,
    /// 最小正式版本号（含），如 `"1.20.5"` 或 `"26.1"`
    pub min_version: Option<String>,
    /// 最大正式版本号（不含），如 `"26.1"` 或 `"1.20.5"`
    pub max_version_exclusive: Option<String>,
    /// 最小快照版本（含），如 `"24w14a"`
    pub min_snapshot: Option<String>,
    /// 最大快照版本（不含），如 `"26w01a"`
    pub max_snapshot_exclusive: Option<String>,
    /// 推荐（及自动下载目标）Java 主版本
    pub recommended_major: u32,
    /// 本机复用时视为兼容的 Java 主版本列表（含 recommended_major）
    pub compatible_majors: Vec<u32>,
    /// 规则依据说明（文档来源）
    pub reference_source: String,
}

/// 返回按现行 Mojang 官方与主流加载器要求整理的默认规则表。
pub fn default_version_rules() -> Vec<MinecraftJavaRule> {
    vec![
        MinecraftJavaRule {
            id: "mc-26.1-plus".to_string(),
            description: "Minecraft 26.1 及以上版本（2026 新版本体系）".to_string(),
            loaders: Vec::new(),
            min_version: Some("26.1".to_string()),
            max_version_exclusive: None,
            min_snapshot: Some("26w01a".to_string()),
            max_snapshot_exclusive: None,
            recommended_major: 25,
            compatible_majors: vec![25],
            reference_source: "Mojang Piston Meta (java-runtime-epsilon) / Minecraft Java Edition 26.1+ 官方要求".to_string(),
        },
        MinecraftJavaRule {
            id: "mc-1.20.5-to-1.21.x".to_string(),
            description: "Minecraft 1.20.5 – 1.21.x（含快照 24w14a 起）".to_string(),
            loaders: Vec::new(),
            min_version: Some("1.20.5".to_string()),
            max_version_exclusive: Some("26.1".to_string()),
            min_snapshot: Some("24w14a".to_string()),
            max_snapshot_exclusive: Some("26w01a".to_string()),
            recommended_major: 21,
            compatible_majors: vec![21],
            reference_source: "Mojang 1.20.5 / 24w14a 官方公告与 Piston Meta (java-runtime-delta)；Fabric / Forge / NeoForge 1.20.5+ 要求".to_string(),
        },
        MinecraftJavaRule {
            id: "mc-1.18-to-1.20.4".to_string(),
            description: "Minecraft 1.18 – 1.20.4（含快照 21w44a – 24w13a）".to_string(),
            loaders: Vec::new(),
            min_version: Some("1.18".to_string()),
            max_version_exclusive: Some("1.20.5".to_string()),
            min_snapshot: Some("21w44a".to_string()),
            max_snapshot_exclusive: Some("24w14a".to_string()),
            recommended_major: 17,
            compatible_majors: vec![17],
            reference_source: "Mojang 1.18 官方发布说明与 Piston Meta (java-runtime-gamma)；Fabric / Forge / NeoForge 1.18–1.20.4 要求".to_string(),
        },
        MinecraftJavaRule {
            id: "mc-1.17-to-1.17.1".to_string(),
            description: "Minecraft 1.17 – 1.17.1（含快照 21w19a – 21w43a）".to_string(),
            loaders: Vec::new(),
            min_version: Some("1.17".to_string()),
            max_version_exclusive: Some("1.18".to_string()),
            min_snapshot: Some("21w19a".to_string()),
            max_snapshot_exclusive: Some("21w44a".to_string()),
            recommended_major: 17,
            compatible_majors: vec![17, 16],
            reference_source: "Mojang 1.17 官方要求（最低 Java 16 java-runtime-alpha，推荐使用向下兼容的 Java 17 LTS）".to_string(),
        },
        MinecraftJavaRule {
            id: "mc-1.16.5-and-older".to_string(),
            description: "Minecraft 1.16.5 及更早版本（1.12.2 / 1.8.9 / 1.7.10 等）".to_string(),
            loaders: Vec::new(),
            min_version: None,
            max_version_exclusive: Some("1.17".to_string()),
            min_snapshot: None,
            max_snapshot_exclusive: Some("21w19a".to_string()),
            recommended_major: 8,
            compatible_majors: vec![8],
            reference_source: "Mojang Piston Meta (jre-legacy) 与 Forge 1.7.10–1.16.5 官方要求".to_string(),
        },
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParsedReleaseVersion {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParsedSnapshotVersion {
    pub year: u32,
    pub week: u32,
    pub revision: char,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParsedMcVersion {
    Release(ParsedReleaseVersion),
    Snapshot(ParsedSnapshotVersion),
    Unknown,
}

/// 解析 Minecraft 版本号字符串。
/// 支持 `1.21.4`、`1.20.5-pre1`、`1.21-rc1`、`26.1`、`24w14a` 等格式。
pub fn parse_mc_version(raw: &str) -> ParsedMcVersion {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return ParsedMcVersion::Unknown;
    }

    if let Some(snap) = parse_snapshot(trimmed) {
        return ParsedMcVersion::Snapshot(snap);
    }

    // 剥离后缀（如 -pre1, -rc1, -snapshot-1）
    let base = trimmed
        .split(['-', ' ', '_'])
        .next()
        .unwrap_or(trimmed);

    if let Some(rel) = parse_release(base) {
        return ParsedMcVersion::Release(rel);
    }

    ParsedMcVersion::Unknown
}

fn parse_release(s: &str) -> Option<ParsedReleaseVersion> {
    let parts: Vec<&str> = s.split('.').collect();
    if parts.len() < 2 || parts.len() > 3 {
        return None;
    }
    let major = parts[0].parse::<u32>().ok()?;
    let minor = parts[1].parse::<u32>().ok()?;
    let patch = if parts.len() == 3 {
        parts[2].parse::<u32>().ok()?
    } else {
        0
    };
    Some(ParsedReleaseVersion {
        major,
        minor,
        patch,
    })
}

fn parse_snapshot(s: &str) -> Option<ParsedSnapshotVersion> {
    let lower = s.to_ascii_lowercase();
    let w_idx = lower.find('w')?;
    let year = lower[..w_idx].parse::<u32>().ok()?;
    let rest = &lower[w_idx + 1..];
    if rest.len() < 2 {
        return None;
    }
    let rev = rest.chars().last()?;
    if !rev.is_ascii_alphabetic() {
        return None;
    }
    let week = rest[..rest.len() - 1].parse::<u32>().ok()?;
    Some(ParsedSnapshotVersion {
        year,
        week,
        revision: rev,
    })
}

/// 按规则表匹配 Minecraft 版本对应的 Java 主版本。
pub fn match_minecraft_version(
    mc_version: &str,
    loader: Option<&str>,
    rules: &[MinecraftJavaRule],
) -> VersionMatchResult {
    let parsed = parse_mc_version(mc_version);

    for rule in rules {
        if !loader_matches(rule, loader) {
            continue;
        }
        if version_matches_rule(parsed, rule) {
            let mut compatible = rule.compatible_majors.clone();
            if !compatible.contains(&rule.recommended_major) {
                compatible.insert(0, rule.recommended_major);
            }
            return VersionMatchResult {
                minecraft_version: mc_version.to_string(),
                loader: loader.map(|s| s.to_string()),
                recommended_major: rule.recommended_major,
                compatible_majors: compatible,
                rule_id: rule.id.clone(),
                rule_description: rule.description.clone(),
                reference_source: rule.reference_source.clone(),
            };
        }
    }

    // 兜底：无法解析的版本号（如特殊愚人节版）默认推荐 Java 21 LTS
    VersionMatchResult {
        minecraft_version: mc_version.to_string(),
        loader: loader.map(|s| s.to_string()),
        recommended_major: 21,
        compatible_majors: vec![21],
        rule_id: "fallback-default".to_string(),
        rule_description: "未命中特定规则，回退至当前主流 LTS（Java 21）".to_string(),
        reference_source: "TMCL 默认回退策略".to_string(),
    }
}

fn loader_matches(rule: &MinecraftJavaRule, loader: Option<&str>) -> bool {
    if rule.loaders.is_empty() {
        return true;
    }
    let Some(actual) = loader else {
        return false;
    };
    rule.loaders
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(actual))
}

fn version_matches_rule(parsed: ParsedMcVersion, rule: &MinecraftJavaRule) -> bool {
    match parsed {
        ParsedMcVersion::Release(rel) => {
            if rule.min_version.is_none() && rule.max_version_exclusive.is_none() {
                return false;
            }
            if let Some(min_s) = &rule.min_version {
                if let Some(min_v) = parse_release(min_s) {
                    if rel < min_v {
                        return false;
                    }
                }
            }
            if let Some(max_s) = &rule.max_version_exclusive {
                if let Some(max_v) = parse_release(max_s) {
                    if rel >= max_v {
                        return false;
                    }
                }
            }
            true
        }
        ParsedMcVersion::Snapshot(snap) => {
            if rule.min_snapshot.is_none() && rule.max_snapshot_exclusive.is_none() {
                return false;
            }
            if let Some(min_s) = &rule.min_snapshot {
                if let Some(min_v) = parse_snapshot(min_s) {
                    if snap < min_v {
                        return false;
                    }
                }
            }
            if let Some(max_s) = &rule.max_snapshot_exclusive {
                if let Some(max_v) = parse_snapshot(max_s) {
                    if snap >= max_v {
                        return false;
                    }
                }
            }
            true
        }
        ParsedMcVersion::Unknown => false,
    }
}
