//! 本地 Java 发现、路径去重与可执行文件探测验证模块。
//!
//! - 扫描范围：`JAVA_HOME`、`PATH`、常见安装目录（Oracle / Eclipse Adoptium / AdoptOpenJDK /
//!   Azul Zulu / Microsoft / BellSoft / Amazon Corretto / Semeru / 官方启动器运行时目录 / `.jdks`）、
//!   本启动器托管目录、用户手动指定路径。
//! - 探测方式：调用 `<java.exe> -XshowSettings:properties -version`（带超时与 Windows 无窗口标志），
//!   解析 `java.version`、`java.vendor`、`os.arch`、`sun.arch.data.model` 及 JRE/JDK 类型。
//! - 安全与去重：路径规范化后严格去重；无法验证的路径标记为 `Unverified`，绝不自动选中。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::java_runtime::config::{MANAGED_MARKER_FILE, ManagedRuntimeMarker};
use crate::java_runtime::messages;
use crate::java_runtime::types::{
    ArchType, JavaRuntimeEntry, JavaRuntimeError, PlatformTarget, RuntimeKind, RuntimeOrigin,
    VerificationStatus,
};

const PROBE_TIMEOUT: Duration = Duration::from_secs(8);

#[derive(Debug, Clone)]
pub struct DiscoveryCandidate {
    pub path: PathBuf,
    pub origin: RuntimeOrigin,
    pub source_detail: String,
    pub managed_marker: Option<ManagedRuntimeMarker>,
}

/// 探测单个 `java.exe` 可执行文件的版本、发行商、架构、是否 64 位与 JRE/JDK 类型。
pub fn probe_java_executable(
    java_path: &Path,
    origin: RuntimeOrigin,
    source_detail: String,
    managed_marker: Option<ManagedRuntimeMarker>,
) -> JavaRuntimeEntry {
    let normalized = normalize_display_path(java_path);
    let id = managed_marker
        .as_ref()
        .map(|m| m.id.clone())
        .unwrap_or_else(|| stable_path_id(&normalized));
    let provider_id = managed_marker.as_ref().map(|m| m.provider_id.clone());
    let installed_at = managed_marker.as_ref().map(|m| m.installed_at);
    let is_managed = origin == RuntimeOrigin::Managed && managed_marker.is_some();

    if !java_path.is_file() {
        return unverified_entry(
            id,
            normalized,
            origin,
            source_detail,
            provider_id,
            is_managed,
            installed_at,
            "文件不存在或不是可执行文件".to_string(),
        );
    }

    match run_java_probe_command(java_path) {
        Ok(output_text) => {
            let parsed = parse_java_probe_output(&output_text, java_path);
            let home_dir = parsed
                .java_home
                .or_else(|| infer_java_home_from_exe(java_path));
            let runtime_kind = detect_runtime_kind(java_path, home_dir.as_deref());

            if parsed.major_version.is_none() || parsed.arch == ArchType::Unknown {
                let reason = if parsed.major_version.is_none() {
                    "无法从 java -XshowSettings:properties -version 输出中解析出有效的 Java 版本号"
                } else {
                    "无法识别该 Java 运行时的 CPU 架构（32/64 位）"
                };
                return JavaRuntimeEntry {
                    id,
                    path: normalized,
                    home_dir,
                    major_version: parsed.major_version,
                    full_version: if parsed.full_version.is_empty() {
                        "未识别".to_string()
                    } else {
                        parsed.full_version
                    },
                    vendor: if parsed.vendor.is_empty() {
                        "未知发行商".to_string()
                    } else {
                        parsed.vendor
                    },
                    arch: parsed.arch,
                    is_64bit: parsed.is_64bit,
                    runtime_kind,
                    origin,
                    source_detail,
                    provider_id,
                    verification_status: VerificationStatus::Unverified,
                    verification_error: Some(reason.to_string()),
                    is_managed,
                    is_default: false,
                    installed_at,
                };
            }

            JavaRuntimeEntry {
                id,
                path: normalized,
                home_dir,
                major_version: parsed.major_version,
                full_version: parsed.full_version,
                vendor: parsed.vendor,
                arch: parsed.arch,
                is_64bit: parsed.is_64bit,
                runtime_kind,
                origin,
                source_detail,
                provider_id,
                verification_status: VerificationStatus::Verified,
                verification_error: None,
                is_managed,
                is_default: false,
                installed_at,
            }
        }
        Err(reason) => unverified_entry(
            id,
            normalized,
            origin,
            source_detail,
            provider_id,
            is_managed,
            installed_at,
            reason,
        ),
    }
}

fn unverified_entry(
    id: String,
    path: String,
    origin: RuntimeOrigin,
    source_detail: String,
    provider_id: Option<String>,
    is_managed: bool,
    installed_at: Option<u64>,
    reason: String,
) -> JavaRuntimeEntry {
    JavaRuntimeEntry {
        id,
        path,
        home_dir: None,
        major_version: None,
        full_version: "未验证".to_string(),
        vendor: "未知".to_string(),
        arch: ArchType::Unknown,
        is_64bit: false,
        runtime_kind: RuntimeKind::Unknown,
        origin,
        source_detail,
        provider_id,
        verification_status: VerificationStatus::Unverified,
        verification_error: Some(reason),
        is_managed,
        is_default: false,
        installed_at,
    }
}

/// 校验用户手动指定的 `java.exe` 路径；若无效、不可执行或架构不匹配则直接拒绝。
pub fn validate_manual_java_path(
    raw_path: &str,
    target_platform: PlatformTarget,
) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
    let trimmed = raw_path.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err(JavaRuntimeError::new(messages::err_manual_path_missing(
            raw_path,
        )));
    }

    let path = PathBuf::from(trimmed);
    if !path.is_file() {
        return Err(JavaRuntimeError::new(messages::err_manual_path_missing(
            trimmed,
        )));
    }

    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let expected_name_ok = if cfg!(windows) {
        file_name.eq_ignore_ascii_case("java.exe") || file_name.eq_ignore_ascii_case("javaw.exe")
    } else {
        file_name == "java"
    };
    if !expected_name_ok {
        return Err(JavaRuntimeError::new(
            messages::err_manual_path_not_java_exe(trimmed),
        ));
    }

    let entry = probe_java_executable(&path, RuntimeOrigin::Manual, "手动指定".to_string(), None);
    if entry.verification_status != VerificationStatus::Verified {
        let reason = entry
            .verification_error
            .clone()
            .unwrap_or_else(|| "无法验证该 Java 可执行文件".to_string());
        return Err(JavaRuntimeError::new(messages::err_manual_path_unverified(
            trimmed, &reason,
        )));
    }

    if entry.arch != target_platform.arch || (target_platform.arch.is_64bit() && !entry.is_64bit) {
        return Err(JavaRuntimeError::new(
            messages::err_manual_path_arch_mismatch(
                trimmed,
                target_platform.arch.as_str(),
                entry.arch.as_str(),
            ),
        ));
    }

    Ok(entry)
}

/// 扫描全部来源（托管目录、手动路径、JAVA_HOME、PATH、常见安装目录）并去重返回。
pub fn discover_all_runtimes(managed_dir: &Path, manual_paths: &[String]) -> Vec<JavaRuntimeEntry> {
    let mut candidates = Vec::new();

    // 1. 启动器托管目录（最高优先级）
    collect_managed_candidates(managed_dir, &mut candidates);

    // 2. 用户手动指定路径
    for raw in manual_paths {
        let p = PathBuf::from(raw.trim());
        candidates.push(DiscoveryCandidate {
            path: p,
            origin: RuntimeOrigin::Manual,
            source_detail: "手动指定".to_string(),
            managed_marker: None,
        });
    }

    // 3. 环境变量（JAVA_HOME / PATH）
    collect_env_candidates(&mut candidates);

    // 4. 常见系统安装目录
    collect_common_dir_candidates(&mut candidates);

    // 5. 严格按规范化路径去重（保留优先级最高的来源）
    let deduped = deduplicate_candidates(candidates);

    let mut entries: Vec<JavaRuntimeEntry> = deduped
        .into_iter()
        .map(|c| probe_java_executable(&c.path, c.origin, c.source_detail, c.managed_marker))
        .collect();

    // 排序：已验证在前 → 托管优先 → 主版本降序 → 路径升序
    entries.sort_by(|a, b| {
        let a_verified = a.verification_status == VerificationStatus::Verified;
        let b_verified = b.verification_status == VerificationStatus::Verified;
        b_verified
            .cmp(&a_verified)
            .then_with(|| b.is_managed.cmp(&a.is_managed))
            .then_with(|| b.major_version.cmp(&a.major_version))
            .then_with(|| a.path.cmp(&b.path))
    });

    entries
}

/// 对候选路径列表按规范化键严格去重（托管 > 手动 > 环境变量 > 目录扫描）。
pub fn deduplicate_candidates(candidates: Vec<DiscoveryCandidate>) -> Vec<DiscoveryCandidate> {
    let mut map: HashMap<String, DiscoveryCandidate> = HashMap::new();

    for cand in candidates {
        let key = canonical_dedup_key(&cand.path);
        match map.get(&key) {
            Some(existing) if origin_priority(existing.origin) >= origin_priority(cand.origin) => {
                // 保留更高优先级的来源
            }
            _ => {
                map.insert(key, cand);
            }
        }
    }

    map.into_values().collect()
}

fn origin_priority(origin: RuntimeOrigin) -> u8 {
    match origin {
        RuntimeOrigin::Managed => 4,
        RuntimeOrigin::Manual => 3,
        RuntimeOrigin::LocalEnv => 2,
        RuntimeOrigin::LocalScan => 1,
    }
}

pub fn canonical_dedup_key(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let cleaned = strip_windows_verbatim_prefix(&resolved.to_string_lossy());
    if cfg!(windows) {
        cleaned.replace('/', "\\").to_ascii_lowercase()
    } else {
        cleaned
    }
}

pub fn normalize_display_path(path: &Path) -> String {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    strip_windows_verbatim_prefix(&resolved.to_string_lossy())
}

fn strip_windows_verbatim_prefix(s: &str) -> String {
    if let Some(stripped) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{stripped}")
    } else if let Some(stripped) = s.strip_prefix(r"\\?\") {
        stripped.to_string()
    } else {
        s.to_string()
    }
}

pub fn stable_path_id(normalized_path: &str) -> String {
    let mut hasher = Sha256::new();
    let key = if cfg!(windows) {
        normalized_path.to_ascii_lowercase()
    } else {
        normalized_path.to_string()
    };
    hasher.update(key.as_bytes());
    let digest = hex::encode(hasher.finalize());
    format!("local-{}", &digest[..12])
}

fn java_binary_name() -> &'static str {
    if cfg!(windows) { "java.exe" } else { "java" }
}

fn collect_managed_candidates(managed_dir: &Path, out: &mut Vec<DiscoveryCandidate>) {
    let Ok(entries) = fs::read_dir(managed_dir) else {
        return;
    };
    let bin_name = java_binary_name();

    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        // 跳过临时暂存目录
        if dir
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.starts_with('.'))
        {
            continue;
        }

        let marker_path = dir.join(MANAGED_MARKER_FILE);
        let marker: Option<ManagedRuntimeMarker> = fs::read_to_string(&marker_path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok());

        let java_path = if let Some(ref m) = marker {
            let candidate = dir.join(&m.java_relative_path);
            if candidate.is_file() {
                Some(candidate)
            } else {
                find_java_exe_in_dir(&dir, bin_name, 3)
            }
        } else {
            find_java_exe_in_dir(&dir, bin_name, 3)
        };

        if let Some(java_exe) = java_path {
            let source_detail = match &marker {
                Some(m) => format!("启动器托管 ({})", m.provider_name),
                None => "托管目录(未标记)".to_string(),
            };
            let origin = if marker.is_some() {
                RuntimeOrigin::Managed
            } else {
                RuntimeOrigin::LocalScan
            };
            out.push(DiscoveryCandidate {
                path: java_exe,
                origin,
                source_detail,
                managed_marker: marker,
            });
        }
    }
}

fn collect_env_candidates(out: &mut Vec<DiscoveryCandidate>) {
    let bin_name = java_binary_name();

    if let Ok(java_home) = std::env::var("JAVA_HOME") {
        let candidate = PathBuf::from(&java_home).join("bin").join(bin_name);
        if candidate.is_file() {
            out.push(DiscoveryCandidate {
                path: candidate,
                origin: RuntimeOrigin::LocalEnv,
                source_detail: "JAVA_HOME".to_string(),
                managed_marker: None,
            });
        }
    }

    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                out.push(DiscoveryCandidate {
                    path: candidate,
                    origin: RuntimeOrigin::LocalEnv,
                    source_detail: "PATH".to_string(),
                    managed_marker: None,
                });
            }
        }
    }
}

fn collect_common_dir_candidates(out: &mut Vec<DiscoveryCandidate>) {
    let bin_name = java_binary_name();
    let mut roots: Vec<(PathBuf, &str)> = Vec::new();

    if cfg!(windows) {
        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".to_string());
        let pf86 = std::env::var("ProgramFiles(x86)")
            .unwrap_or_else(|_| r"C:\Program Files (x86)".to_string());

        for (base, label) in [
            (PathBuf::from(&pf).join("Java"), "Oracle / OpenJDK"),
            (PathBuf::from(&pf86).join("Java"), "Oracle / OpenJDK (x86)"),
            (
                PathBuf::from(&pf).join("Eclipse Adoptium"),
                "Eclipse Adoptium",
            ),
            (PathBuf::from(&pf).join("AdoptOpenJDK"), "AdoptOpenJDK"),
            (PathBuf::from(&pf).join("Zulu"), "Azul Zulu"),
            (PathBuf::from(&pf).join("Azul"), "Azul"),
            (PathBuf::from(&pf).join("Microsoft"), "Microsoft OpenJDK"),
            (PathBuf::from(&pf).join("BellSoft"), "BellSoft Liberica"),
            (
                PathBuf::from(&pf).join("Amazon Corretto"),
                "Amazon Corretto",
            ),
            (PathBuf::from(&pf).join("Semeru"), "IBM Semeru"),
            (
                PathBuf::from(&pf86)
                    .join("Minecraft Launcher")
                    .join("runtime"),
                "官方启动器内置",
            ),
        ] {
            roots.push((base, label));
        }

        if let Ok(local_app) = std::env::var("LOCALAPPDATA") {
            roots.push((
                PathBuf::from(&local_app)
                    .join("Packages")
                    .join("Microsoft.4297127D64EC6_8wekyb3d8bbwe")
                    .join("LocalCache")
                    .join("Local")
                    .join("runtime"),
                "官方启动器内置(Store)",
            ));
            roots.push((
                PathBuf::from(&local_app)
                    .join("Programs")
                    .join("Eclipse Adoptium"),
                "Eclipse Adoptium",
            ));
        }

        if let Some(home) = dirs::home_dir() {
            roots.push((home.join(".jdks"), "用户目录(.jdks)"));
        }
    } else {
        roots.push((PathBuf::from("/usr/lib/jvm"), "系统目录(/usr/lib/jvm)"));
        if let Some(home) = dirs::home_dir() {
            roots.push((home.join(".jdks"), "用户目录(.jdks)"));
        }
    }

    for (root, label) in roots {
        if !root.is_dir() {
            continue;
        }
        let mut found = Vec::new();
        scan_dir_for_java(&root, bin_name, 4, &mut found);
        for path in found {
            out.push(DiscoveryCandidate {
                path,
                origin: RuntimeOrigin::LocalScan,
                source_detail: format!("本机目录 ({label})"),
                managed_marker: None,
            });
        }
    }
}

fn scan_dir_for_java(dir: &Path, bin_name: &str, max_depth: usize, out: &mut Vec<PathBuf>) {
    let direct = dir.join("bin").join(bin_name);
    if direct.is_file() {
        out.push(direct);
    }
    let nested_jre = dir.join("jre").join("bin").join(bin_name);
    if nested_jre.is_file() {
        out.push(nested_jre);
    }
    if max_depth == 0 {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            // 避免深入非根目录结构（如 bin / lib / jmods / conf）
            if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
                if matches!(
                    name.to_ascii_lowercase().as_str(),
                    "bin" | "lib" | "jmods" | "conf" | "include" | "legal" | "man"
                ) {
                    continue;
                }
            }
            scan_dir_for_java(&path, bin_name, max_depth - 1, out);
        }
    }
}

pub fn find_java_exe_in_dir(dir: &Path, bin_name: &str, max_depth: usize) -> Option<PathBuf> {
    let direct = dir.join("bin").join(bin_name);
    if direct.is_file() {
        return Some(direct);
    }
    if max_depth == 0 {
        return None;
    }
    let entries = fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if let Some(found) = find_java_exe_in_dir(&path, bin_name, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

fn run_java_probe_command(java_path: &Path) -> Result<String, String> {
    let mut cmd = Command::new(java_path);
    cmd.args(["-XshowSettings:properties", "-version"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("无法启动可执行文件：{e}"))?;

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) => {
                if start.elapsed() > PROBE_TIMEOUT {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err("执行 java -version 超时（超过 8 秒），已终止探测".to_string());
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => return Err(format!("等待 Java 进程退出失败：{e}")),
        }
    }

    let output = child
        .wait_with_output()
        .map_err(|e| format!("读取 Java 探测输出失败：{e}"))?;

    if !output.status.success() {
        return Err(format!(
            "Java 进程异常退出（退出码：{:?}）",
            output.status.code()
        ));
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    Ok(format!("{stderr}\n{stdout}"))
}

#[derive(Debug, Default)]
pub struct ParsedProbeOutput {
    pub major_version: Option<u32>,
    pub full_version: String,
    pub vendor: String,
    pub arch: ArchType,
    pub is_64bit: bool,
    pub java_home: Option<String>,
}

/// 解析 `java -XshowSettings:properties -version` 的输出文本。
pub fn parse_java_probe_output(output: &str, _java_path: &Path) -> ParsedProbeOutput {
    let mut props: HashMap<String, String> = HashMap::new();
    let mut banner_version: Option<String> = None;
    let mut mentions_64bit = false;
    let mut mentions_32bit = false;

    for raw_line in output.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            continue;
        }
        if line.contains("64-Bit") || line.contains("64-bit") {
            mentions_64bit = true;
        }
        if line.contains("32-Bit") || line.contains("32-bit") || line.contains("Client VM") {
            mentions_32bit = true;
        }

        if let Some((k, v)) = line.split_once('=') {
            let key = k.trim();
            let val = v.trim();
            if !key.is_empty() && !key.contains(' ') {
                props.insert(key.to_string(), val.to_string());
            }
        }

        if banner_version.is_none()
            && (line.starts_with("openjdk version ") || line.starts_with("java version "))
        {
            if let Some(first_q) = line.find('"') {
                if let Some(second_q) = line[first_q + 1..].find('"') {
                    banner_version = Some(line[first_q + 1..first_q + 1 + second_q].to_string());
                }
            }
        }
    }

    let full_version = props
        .get("java.runtime.version")
        .or_else(|| props.get("java.version"))
        .cloned()
        .or(banner_version)
        .unwrap_or_default();

    let version_for_major = props
        .get("java.version")
        .map(|s| s.as_str())
        .unwrap_or(full_version.as_str());
    let major_version = parse_java_major_version(version_for_major);

    let vendor = props
        .get("java.vendor")
        .cloned()
        .or_else(|| props.get("java.vm.vendor").cloned())
        .unwrap_or_default();

    let data_model_64 = props
        .get("sun.arch.data.model")
        .map(|v| v == "64")
        .unwrap_or(false);
    let data_model_32 = props
        .get("sun.arch.data.model")
        .map(|v| v == "32")
        .unwrap_or(false);

    let os_arch = props
        .get("os.arch")
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default();

    let arch = match os_arch.as_str() {
        "amd64" | "x86_64" | "x64" => ArchType::X64,
        "aarch64" | "arm64" => ArchType::Arm64,
        "x86" | "i386" | "i486" | "i586" | "i686" => ArchType::X86,
        _ => {
            if mentions_64bit || data_model_64 {
                if cfg!(target_arch = "aarch64") {
                    ArchType::Arm64
                } else {
                    ArchType::X64
                }
            } else if mentions_32bit || data_model_32 {
                ArchType::X86
            } else {
                ArchType::Unknown
            }
        }
    };

    let is_64bit = if data_model_64 {
        true
    } else if data_model_32 {
        false
    } else {
        arch.is_64bit() || mentions_64bit
    };

    ParsedProbeOutput {
        major_version,
        full_version,
        vendor,
        arch,
        is_64bit,
        java_home: props.get("java.home").cloned(),
    }
}

/// 解析 Java 主版本号：
/// - `"1.8.0_382"` -> `Some(8)`
/// - `"1.7.0_80"` -> `Some(7)`
/// - `"17.0.12+7"` -> `Some(17)`
/// - `"21.0.3"` -> `Some(21)`
/// - `"25-ea"` -> `Some(25)`
pub fn parse_java_major_version(raw: &str) -> Option<u32> {
    let cleaned = raw.trim().trim_matches('"');
    if cleaned.is_empty() {
        return None;
    }
    let numeric_prefix: String = cleaned
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let mut parts = numeric_prefix.split('.').filter(|s| !s.is_empty());
    let first = parts.next()?.parse::<u32>().ok()?;
    if first == 1 {
        let second = parts.next()?.parse::<u32>().ok()?;
        Some(second)
    } else if first >= 5 {
        Some(first)
    } else {
        None
    }
}

fn infer_java_home_from_exe(java_exe: &Path) -> Option<String> {
    let bin_dir = java_exe.parent()?;
    let home = bin_dir.parent()?;
    Some(normalize_display_path(home))
}

fn detect_runtime_kind(java_exe: &Path, java_home: Option<&str>) -> RuntimeKind {
    let javac_name = if cfg!(windows) { "javac.exe" } else { "javac" };
    if let Some(bin_dir) = java_exe.parent() {
        if bin_dir.join(javac_name).is_file() {
            return RuntimeKind::Jdk;
        }
    }
    if let Some(home) = java_home {
        let home_path = Path::new(home);
        if home_path.join("bin").join(javac_name).is_file() || home_path.join("jmods").is_dir() {
            return RuntimeKind::Jdk;
        }
    }
    RuntimeKind::Jre
}
