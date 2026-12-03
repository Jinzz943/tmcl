//! 把 Minecraft 版本 JSON 与资源索引规划成可校验的下载任务。
//!
//! 只收录当前操作系统需要的依赖库和原生库，并拒绝绝对路径、`..` 与超大清单。

use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use serde::Deserialize;

use crate::client_download::source::{self, ClientDownloadConfig};

pub(crate) const MAX_LIBRARIES: usize = 4_000;
pub(crate) const MAX_ASSETS: usize = 100_000;
pub(crate) const MAX_TOTAL_BYTES: u64 = 8 * 1024 * 1024 * 1024;
pub(crate) const MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HostOsKind {
    Windows,
    Osx,
    Linux,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostEnv {
    pub os: HostOsKind,
    pub arch: &'static str,
}

impl HostEnv {
    pub(crate) fn current() -> Self {
        let os = match std::env::consts::OS {
            "windows" => HostOsKind::Windows,
            "macos" => HostOsKind::Osx,
            "linux" => HostOsKind::Linux,
            _ => HostOsKind::Unknown,
        };
        Self {
            os,
            arch: std::env::consts::ARCH,
        }
    }

    pub(crate) fn windows_x64() -> Self {
        Self {
            os: HostOsKind::Windows,
            arch: "x86_64",
        }
    }

    pub(crate) fn bits(self) -> &'static str {
        if self.arch == "x86" || self.arch == "arm" {
            "32"
        } else {
            "64"
        }
    }

    fn os_name_matches(self, name: &str) -> bool {
        matches!(
            (self.os, name.to_ascii_lowercase().as_str()),
            (HostOsKind::Windows, "windows")
                | (HostOsKind::Osx, "osx" | "macos")
                | (HostOsKind::Linux, "linux")
        )
    }

    fn arch_matches(self, rule_arch: &str) -> bool {
        let rule = rule_arch.trim();
        if rule.eq_ignore_ascii_case(self.arch) {
            return true;
        }
        if rule.eq_ignore_ascii_case("x86") {
            return self.arch == "x86" || self.arch == "arm";
        }
        if rule.eq_ignore_ascii_case("x86_64") || rule.eq_ignore_ascii_case("amd64") {
            return self.arch == "x86_64";
        }
        false
    }
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RuleDoc {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRuleDoc>,
    #[serde(default)]
    pub features: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct OsRuleDoc {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct VersionDocument {
    pub id: String,
    #[serde(default)]
    pub downloads: HashMap<String, RemoteFile>,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndexRef,
    #[serde(default)]
    pub libraries: Vec<LibraryDoc>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AssetIndexRef {
    pub id: String,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct RemoteFile {
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LibraryDoc {
    pub name: String,
    #[serde(default = "default_true")]
    pub downloadable: bool,
    #[serde(default)]
    pub downloads: Option<LibraryDownloadsDoc>,
    #[serde(default)]
    pub natives: Option<HashMap<String, String>>,
    #[serde(default)]
    pub rules: Option<Vec<RuleDoc>>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub checksums: Option<Vec<String>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LibraryDownloadsDoc {
    #[serde(default)]
    pub artifact: Option<LibraryArtifact>,
    #[serde(default)]
    pub classifiers: Option<HashMap<String, LibraryArtifact>>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LibraryArtifact {
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub sha1: String,
    #[serde(default)]
    pub size: u64,
    pub url: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AssetIndexDocument {
    #[serde(default)]
    pub objects: HashMap<String, AssetObject>,
    #[serde(rename = "virtual", default)]
    pub virtual_assets: bool,
    #[serde(rename = "map_to_resources", default)]
    pub map_to_resources: bool,
}

#[derive(Debug, Deserialize)]
pub(crate) struct AssetObject {
    pub hash: String,
    #[serde(default)]
    pub size: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct PlannedFile {
    pub label: String,
    pub urls: Vec<String>,
    pub dest: PathBuf,
    pub sha1: String,
    pub size: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct VirtualCopy {
    pub source: PathBuf,
    pub dest: PathBuf,
}

#[derive(Debug)]
pub(crate) struct DownloadPlan {
    pub asset_index_id: String,
    pub client_sha1: String,
    pub files: Vec<PlannedFile>,
    pub virtual_copies: Vec<VirtualCopy>,
    pub resource_copies: Vec<VirtualCopy>,
}

fn default_true() -> bool {
    true
}

pub(crate) fn parse_version_document(bytes: &[u8]) -> Result<VersionDocument, String> {
    serde_json::from_slice(bytes).map_err(|err| format!("无法解析版本元数据：{err}"))
}

pub(crate) fn parse_asset_index(bytes: &[u8]) -> Result<AssetIndexDocument, String> {
    serde_json::from_slice(bytes).map_err(|err| format!("无法解析资源索引：{err}"))
}

pub(crate) fn validate_version_id(id: &str) -> Result<(), String> {
    if id.is_empty() || id.len() > 80 || id.trim() != id || id.ends_with('.') {
        return Err(format!("版本号无效：{id}"));
    }
    if id.contains("..") || id.contains('/') || id.contains('\\') {
        return Err(format!("版本号无效：{id}"));
    }
    let ok = id
        .chars()
        .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | ' ' | '+'));
    if !ok {
        return Err(format!("版本号包含不允许的字符：{id}"));
    }
    Ok(())
}

pub(crate) fn safe_join(root: &Path, rel: &str) -> Result<PathBuf, String> {
    if rel.is_empty() || rel.contains('\0') {
        return Err(format!("非法相对路径：{rel}"));
    }
    if rel.starts_with('/') || rel.starts_with('\\') {
        return Err(format!("拒绝绝对路径：{rel}"));
    }
    let rel_path = Path::new(rel);
    if rel_path.is_absolute() {
        return Err(format!("拒绝绝对路径：{rel}"));
    }

    let mut out = root.to_path_buf();
    for component in rel_path.components() {
        match component {
            Component::Normal(part) => {
                let text = part.to_string_lossy();
                if text == ".." || text == "." || text.contains(':') || text.contains('\\') {
                    return Err(format!("拒绝不安全路径：{rel}"));
                }
                out.push(part);
            }
            Component::CurDir => {}
            _ => return Err(format!("拒绝不安全路径：{rel}")),
        }
    }
    Ok(out)
}

pub(crate) fn normalize_sha1(value: &str) -> Result<String, String> {
    let normalized = value.trim().to_ascii_lowercase();
    if normalized.len() == 40 && normalized.chars().all(|ch| ch.is_ascii_hexdigit()) {
        Ok(normalized)
    } else {
        Err(format!("无效的 SHA-1：{value}"))
    }
}

pub(crate) fn maven_relative_path(coordinate: &str) -> Result<String, String> {
    let (coord, ext) = match coordinate.split_once('@') {
        Some((coord, ext)) => (coord, ext),
        None => (coordinate, "jar"),
    };
    if ext.is_empty() || ext.contains('/') || ext.contains('\\') || ext.contains(':') {
        return Err(format!("无法解析依赖坐标：{coordinate}"));
    }
    let parts: Vec<&str> = coord.split(':').collect();
    if parts.len() < 3 || parts.len() > 4 {
        return Err(format!("无法解析依赖坐标：{coordinate}"));
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let classifier = if parts.len() == 4 {
        Some(parts[3])
    } else {
        None
    };
    for segment in [group, artifact, version].into_iter().chain(classifier) {
        if !valid_maven_segment(segment) {
            return Err(format!("无法解析依赖坐标：{coordinate}"));
        }
    }
    let file_name = match classifier {
        Some(classifier) => format!("{artifact}-{version}-{classifier}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Ok(format!(
        "{}/{artifact}/{version}/{file_name}",
        group.replace('.', "/")
    ))
}

fn valid_maven_segment(segment: &str) -> bool {
    !segment.is_empty()
        && segment != "."
        && segment != ".."
        && !segment.contains('/')
        && !segment.contains('\\')
        && !segment.contains(':')
}

/// Mojang 规则：没有规则时允许；有规则时从拒绝开始，后匹配的规则覆盖先前结果。
pub(crate) fn library_allowed(rules: Option<&[RuleDoc]>, host: &HostEnv) -> bool {
    let Some(rules) = rules else {
        return true;
    };
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        if !rule_matches(rule, host) {
            continue;
        }
        allowed = rule.action.eq_ignore_ascii_case("allow");
    }
    allowed
}

fn rule_matches(rule: &RuleDoc, host: &HostEnv) -> bool {
    if rule.features.is_some() {
        return false;
    }
    if let Some(os) = &rule.os {
        if let Some(name) = &os.name {
            if !host.os_name_matches(name) {
                return false;
            }
        }
        if let Some(arch) = &os.arch {
            if !host.arch_matches(arch) {
                return false;
            }
        }
        if os.version.is_some() {
            return false;
        }
    }
    true
}

pub(crate) fn build_plan(
    version: &VersionDocument,
    assets: &AssetIndexDocument,
    minecraft_dir: &Path,
    host: &HostEnv,
    config: &ClientDownloadConfig,
    asset_base: &str,
) -> Result<DownloadPlan, String> {
    validate_version_id(&version.id)?;
    validate_version_id(&version.asset_index.id)?;
    if version.libraries.len() > MAX_LIBRARIES {
        return Err(format!(
            "依赖库数量异常（{}），已拒绝下载",
            version.libraries.len()
        ));
    }
    if assets.objects.len() > MAX_ASSETS {
        return Err(format!(
            "资源数量异常（{}），已拒绝下载",
            assets.objects.len()
        ));
    }

    let mut files = Vec::new();
    let mut seen: HashMap<PathBuf, String> = HashMap::new();

    let client = version
        .downloads
        .get("client")
        .ok_or_else(|| format!("版本 {} 没有客户端下载项", version.id))?;
    let client_sha1 = normalize_sha1(&client.sha1)?;
    let client_rel = format!("versions/{id}/{id}.jar", id = version.id);
    push_file(
        &mut files,
        &mut seen,
        minecraft_dir,
        &client_rel,
        format!("客户端 {}", version.id),
        &client.url,
        &client_sha1,
        client.size,
        config,
    )?;

    for library in &version.libraries {
        if !library.downloadable || !library_allowed(library.rules.as_deref(), host) {
            continue;
        }
        if let Some(downloads) = &library.downloads {
            if let Some(artifact) = &downloads.artifact {
                let relative = artifact_relative_path(&library.name, artifact, None)?;
                let sha1 = artifact_sha1(artifact, library)?;
                push_file(
                    &mut files,
                    &mut seen,
                    minecraft_dir,
                    &format!("libraries/{relative}"),
                    format!("依赖库 {}", library.name),
                    &artifact.url,
                    &sha1,
                    artifact.size,
                    config,
                )?;
            }
            if let Some(classifier) = library
                .natives
                .as_ref()
                .and_then(|natives| native_classifier(natives, host))
            {
                let classifiers = downloads
                    .classifiers
                    .as_ref()
                    .ok_or_else(|| format!("依赖库 {} 缺少当前平台的原生库", library.name))?;
                let artifact = classifiers.get(&classifier).ok_or_else(|| {
                    format!("依赖库 {} 缺少原生库分类 {classifier}", library.name)
                })?;
                let relative = artifact_relative_path(&library.name, artifact, Some(&classifier))?;
                let sha1 = artifact_sha1(artifact, library)?;
                push_file(
                    &mut files,
                    &mut seen,
                    minecraft_dir,
                    &format!("libraries/{relative}"),
                    format!("原生库 {} ({classifier})", library.name),
                    &artifact.url,
                    &sha1,
                    artifact.size,
                    config,
                )?;
            }
        } else {
            let relative = maven_relative_path(&library.name)?;
            let sha1 = library
                .checksums
                .as_ref()
                .and_then(|items| items.first())
                .ok_or_else(|| format!("依赖库 {} 缺少 SHA-1", library.name))?;
            let sha1 = normalize_sha1(sha1)?;
            let base = library
                .url
                .as_deref()
                .unwrap_or("https://libraries.minecraft.net/");
            let url = format!("{}/{}", base.trim_end_matches('/'), relative);
            push_file(
                &mut files,
                &mut seen,
                minecraft_dir,
                &format!("libraries/{relative}"),
                format!("依赖库 {}", library.name),
                &url,
                &sha1,
                0,
                config,
            )?;
        }
    }

    let mut virtual_copies = Vec::new();
    let mut resource_copies = Vec::new();
    for (logical, object) in &assets.objects {
        if logical.is_empty() || logical.trim().is_empty() {
            return Err("资源索引包含空路径".to_string());
        }
        let hash = normalize_sha1(&object.hash)?;
        let object_rel = format!("assets/objects/{}/{}", &hash[..2], hash);
        let official_url = source::asset_object_url(asset_base, &hash)?;
        let source_path = push_file(
            &mut files,
            &mut seen,
            minecraft_dir,
            &object_rel,
            format!("资源 {logical}"),
            &official_url,
            &hash,
            object.size,
            config,
        )?;
        if assets.virtual_assets {
            let dest = safe_join(
                minecraft_dir,
                &format!("assets/virtual/{}/{logical}", version.asset_index.id),
            )?;
            virtual_copies.push(VirtualCopy {
                source: source_path.clone(),
                dest,
            });
        }
        if assets.map_to_resources {
            let dest = safe_join(minecraft_dir, &format!("resources/{logical}"))?;
            resource_copies.push(VirtualCopy {
                source: source_path,
                dest,
            });
        }
    }

    let total_bytes = files
        .iter()
        .fold(0u64, |sum, file| sum.saturating_add(file.size));
    if total_bytes > MAX_TOTAL_BYTES {
        return Err("计划下载的总体积异常，已拒绝".to_string());
    }

    Ok(DownloadPlan {
        asset_index_id: version.asset_index.id.clone(),
        client_sha1,
        files,
        virtual_copies,
        resource_copies,
    })
}

fn artifact_sha1(artifact: &LibraryArtifact, library: &LibraryDoc) -> Result<String, String> {
    if !artifact.sha1.trim().is_empty() {
        return normalize_sha1(&artifact.sha1);
    }
    let fallback = library
        .checksums
        .as_ref()
        .and_then(|items| items.first())
        .ok_or_else(|| format!("依赖库 {} 缺少 SHA-1", library.name))?;
    normalize_sha1(fallback)
}

fn artifact_relative_path(
    name: &str,
    artifact: &LibraryArtifact,
    classifier: Option<&str>,
) -> Result<String, String> {
    if let Some(path) = artifact.path.as_deref() {
        let trimmed = path.trim().trim_start_matches('/').replace('\\', "/");
        if !trimmed.is_empty() {
            return Ok(trimmed);
        }
    }
    if let Some(classifier) = classifier {
        let coordinate = if name.split(':').count() >= 4 {
            name.to_string()
        } else {
            format!("{name}:{classifier}")
        };
        return maven_relative_path(&coordinate);
    }
    maven_relative_path(name)
}

fn native_classifier(natives: &HashMap<String, String>, host: &HostEnv) -> Option<String> {
    let key = match host.os {
        HostOsKind::Windows => "windows",
        HostOsKind::Osx => "osx",
        HostOsKind::Linux => "linux",
        HostOsKind::Unknown => return None,
    };
    let template = natives.get(key)?;
    Some(template.replace("${arch}", host.bits()))
}

fn push_file(
    files: &mut Vec<PlannedFile>,
    seen: &mut HashMap<PathBuf, String>,
    minecraft_dir: &Path,
    relative: &str,
    label: String,
    url: &str,
    sha1: &str,
    size: u64,
    config: &ClientDownloadConfig,
) -> Result<PathBuf, String> {
    if size > MAX_FILE_BYTES {
        return Err(format!("{label} 超过单文件大小上限"));
    }
    let sha1 = normalize_sha1(sha1)?;
    let dest = safe_join(minecraft_dir, relative)?;
    if let Some(previous) = seen.get(&dest) {
        if previous != &sha1 {
            return Err(format!("路径「{relative}」出现了不同的校验和"));
        }
        return Ok(dest);
    }
    let urls = source::candidate_urls(url, config);
    if urls.is_empty() || urls.iter().any(|item| item.trim().is_empty()) {
        return Err(format!("{label} 缺少下载地址"));
    }
    seen.insert(dest.clone(), sha1.clone());
    files.push(PlannedFile {
        label,
        urls,
        dest: dest.clone(),
        sha1,
        size,
    });
    Ok(dest)
}
