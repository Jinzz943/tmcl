//! Modrinth 模组市场：按类型、加载器、游戏版本检索，并导入到指定实例。
//!
//! 版本查询与项目详情走 `ferinth`。搜索不走 `Facet` 序列化：该实现会把
//! `categories:fabric` 编成带空格的 `categories: fabric`，并把项目类型编成
//! `project_type:Mod`，Modrinth 会忽略这些条件。搜索改为直接请求 API v2。

use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use ferinth::structures::project::ProjectType;
use ferinth::structures::version::{
    AdditionalFileType, DependencyType, Status, Version, VersionType,
};
use serde::{Deserialize, Serialize};
use url::Host;

use crate::models::{InstanceProfile, ModLoader};

const MODRINTH_SEARCH: &str = "https://api.modrinth.com/v2/search";
const USER_AGENT: &str = concat!(
    "TMCL/",
    env!("CARGO_PKG_VERSION"),
    " (Modrinth API; +https://github.com/Jinzz943/tmcl)"
);
const MAX_FILE_BYTES: usize = 200 * 1024 * 1024;
pub(crate) const MAX_PACK_BYTES: usize = 300 * 1024 * 1024;
pub(crate) const MAX_PACK_FILES: usize = 500;
pub(crate) const MAX_PACK_TOTAL: u64 = 2 * 1024 * 1024 * 1024;
pub(crate) const MAX_PROJECTS: usize = 32;
pub(crate) const MAX_DEPTH: usize = 8;

const PROJECT_TYPES: &[&str] = &["mod", "shader", "resourcepack", "datapack", "modpack"];
const LOADERS: &[&str] = &["fabric", "quilt", "forge", "neoforge"];
const SORTS: &[&str] = &["relevance", "downloads", "follows", "newest", "updated"];

fn default_market_source() -> String {
    "modrinth".to_string()
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceSearchRequest {
    pub query: String,
    #[serde(default)]
    pub project_type: Option<String>,
    #[serde(default)]
    pub loader: Option<String>,
    #[serde(default)]
    pub game_version: Option<String>,
    pub sort: String,
    pub offset: usize,
    pub limit: usize,
    /// `modrinth` 或 `curseforge`。缺省时按 Modrinth 处理，避免旧调用失效。
    #[serde(default = "default_market_source")]
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceHit {
    pub project_id: String,
    pub slug: String,
    pub title: String,
    pub description: String,
    pub author: String,
    pub project_type: String,
    pub downloads: u64,
    pub follows: u64,
    pub icon_url: Option<String>,
    pub categories: Vec<String>,
    pub display_categories: Vec<String>,
    pub game_versions: Vec<String>,
    pub latest_version: String,
    pub date_modified: String,
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MarketplaceSearchResponse {
    pub hits: Vec<MarketplaceHit>,
    pub offset: u64,
    pub limit: u64,
    pub total_hits: u64,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMarketplaceRequest {
    pub instance_id: String,
    pub project_id: String,
    #[serde(default = "default_market_source")]
    pub source: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledMarketplaceFile {
    pub project_id: String,
    pub title: String,
    pub project_type: String,
    pub version_number: String,
    pub filename: String,
    pub relative_dir: String,
    pub skipped_existing: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportMarketplaceResult {
    pub instance_id: String,
    pub instance_name: String,
    pub project_title: String,
    pub installed: Vec<InstalledMarketplaceFile>,
    pub warnings: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct SearchBody {
    hits: Vec<SearchHitRaw>,
    offset: u64,
    limit: u64,
    total_hits: u64,
}

#[derive(Debug, Deserialize)]
struct SearchHitRaw {
    #[serde(default)]
    slug: Option<String>,
    title: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    project_type: String,
    #[serde(default)]
    downloads: u64,
    #[serde(default)]
    icon_url: Option<String>,
    project_id: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    display_categories: Vec<String>,
    #[serde(default, rename = "versions")]
    game_versions: Vec<String>,
    #[serde(default)]
    follows: u64,
    #[serde(default)]
    date_modified: String,
    #[serde(default)]
    latest_version: String,
}

#[derive(Clone)]
pub(crate) struct RemoteFile {
    pub(crate) filename: String,
    pub(crate) url: String,
    pub(crate) sha1: Option<String>,
    pub(crate) sha512: Option<String>,
}

#[derive(Deserialize)]
struct MrIndex {
    #[serde(rename = "formatVersion")]
    format_version: u32,
    #[serde(default, rename = "versionId")]
    version_id: Option<String>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
    #[serde(default)]
    files: Vec<MrFile>,
}

#[derive(Deserialize)]
struct MrFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    downloads: Vec<String>,
    #[serde(default, rename = "fileSize")]
    file_size: Option<u64>,
    #[serde(default)]
    env: Option<MrEnv>,
}

#[derive(Deserialize)]
struct MrEnv {
    #[serde(default)]
    client: Option<String>,
}

enum Work {
    Expand {
        project_id: String,
        pinned: Option<String>,
        depth: usize,
        is_root: bool,
    },
    PlaceFile {
        project_id: String,
        title: String,
        project_type: String,
        version_number: String,
        file: RemoteFile,
        is_root: bool,
    },
    PlacePack {
        title: String,
        project_id: String,
        version: Version,
    },
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub async fn search_marketplace(
    client: &reqwest::Client,
    request: MarketplaceSearchRequest,
) -> Result<MarketplaceSearchResponse, String> {
    let source = request.source.trim();
    if !source.is_empty() && !source.eq_ignore_ascii_case("modrinth") {
        return Err("不支持的市场来源".into());
    }
    let query = clean_query(&request.query);
    let project_type = blank_to_none(request.project_type);
    let loader = blank_to_none(request.loader);
    let game_version = blank_to_none(request.game_version);
    let sort = request.sort.trim().to_ascii_lowercase();
    if !SORTS.contains(&sort.as_str()) {
        return Err("不支持的排序方式".into());
    }
    if request.offset > 1000 {
        return Err("分页偏移过大".into());
    }
    let limit = request.limit.clamp(1, 48);
    let facets = build_search_facets(
        project_type.as_deref(),
        loader.as_deref(),
        game_version.as_deref(),
    )?;

    let limit_s = limit.to_string();
    let offset_s = request.offset.to_string();
    let facets_json = if facets.is_empty() {
        None
    } else {
        Some(serde_json::to_string(&facets).map_err(|e| format!("无法编码筛选条件：{e}"))?)
    };

    let mut builder = client
        .get(MODRINTH_SEARCH)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .timeout(std::time::Duration::from_secs(30))
        .query(&[
            ("query", query.as_str()),
            ("index", sort.as_str()),
            ("limit", limit_s.as_str()),
            ("offset", offset_s.as_str()),
        ]);
    if let Some(facets_json) = facets_json.as_deref() {
        builder = builder.query(&[("facets", facets_json)]);
    }

    let response = builder
        .send()
        .await
        .map_err(|e| format!("无法连接 Modrinth：{e}"))?;
    let status = response.status();
    if status.as_u16() == 429 {
        return Err("Modrinth 请求过于频繁，请稍后再试".into());
    }
    if !status.is_success() {
        return Err(format!("Modrinth 搜索失败（HTTP {status}）"));
    }
    let body: SearchBody = response
        .json()
        .await
        .map_err(|e| format!("无法解析 Modrinth 搜索结果：{e}"))?;

    Ok(MarketplaceSearchResponse {
        hits: body
            .hits
            .into_iter()
            .map(|hit| MarketplaceHit {
                slug: hit.slug.unwrap_or_else(|| hit.project_id.clone()),
                project_id: hit.project_id,
                title: hit.title,
                description: hit.description,
                author: hit.author,
                project_type: hit.project_type,
                downloads: hit.downloads,
                follows: hit.follows,
                icon_url: hit.icon_url,
                categories: hit.categories,
                display_categories: hit.display_categories,
                game_versions: hit.game_versions,
                latest_version: hit.latest_version,
                date_modified: hit.date_modified,
                source: "modrinth".into(),
            })
            .collect(),
        offset: body.offset,
        limit: body.limit,
        total_hits: body.total_hits,
    })
}

pub async fn import_marketplace(
    modrinth: &ferinth::Ferinth<()>,
    client: &reqwest::Client,
    profile: &InstanceProfile,
    cache_dir: &Path,
    project_id: &str,
) -> Result<ImportMarketplaceResult, String> {
    let project_id = project_id.trim();
    if project_id.is_empty() {
        return Err("缺少项目 ID".into());
    }
    if profile.game_dir.trim().is_empty() {
        return Err("实例目录无效".into());
    }

    let mut stack = vec![Work::Expand {
        project_id: project_id.to_string(),
        pinned: None,
        depth: 0,
        is_root: true,
    }];
    let mut visited = HashSet::new();
    let mut installed = Vec::new();
    let mut warnings = Vec::new();
    let mut root_title = String::new();

    while let Some(work) = stack.pop() {
        match work {
            Work::Expand {
                project_id,
                pinned,
                depth,
                is_root,
            } => {
                if !visited.insert(project_id.clone()) {
                    continue;
                }
                if visited.len() > MAX_PROJECTS {
                    return Err("必需依赖过多，已停止自动安装".into());
                }
                if depth > MAX_DEPTH {
                    return Err("依赖层级过深，已停止自动安装".into());
                }

                let project = modrinth
                    .project_get(&project_id)
                    .await
                    .map_err(map_ferinth_error)?;
                let slug = project_type_slug(project.project_type);
                let title = project.title.clone();
                if is_root {
                    root_title = title.clone();
                }
                if matches!(slug, "plugin" | "minecraft_java_server" | "other") {
                    return Err(format!("「{title}」不能导入到客户端实例"));
                }
                if slug == "mod" && profile.loader == ModLoader::Vanilla {
                    return Err(format!(
                        "实例「{}」是原版。安装模组需要 Fabric、Quilt、Forge 或 NeoForge 实例",
                        profile.name
                    ));
                }

                let version = resolve_version(
                    modrinth,
                    &project_id,
                    pinned.as_deref(),
                    profile,
                    slug,
                    &title,
                    &mut warnings,
                )
                .await?;

                if slug == "modpack" {
                    stack.push(Work::PlacePack {
                        title,
                        project_id,
                        version,
                    });
                    continue;
                }

                content_dir(slug)?;
                let file = select_primary_file(&version.files)?;
                let mut required = Vec::new();
                for dep in &version.dependencies {
                    if dep.dependency_type != DependencyType::Required {
                        continue;
                    }
                    match dep
                        .project_id
                        .as_deref()
                        .map(str::trim)
                        .filter(|id| !id.is_empty())
                    {
                        Some(dep_id) => required.push((dep_id.to_string(), dep.version_id.clone())),
                        None => {
                            if let Some(name) = dep.file_name.as_deref().filter(|n| !n.is_empty()) {
                                warnings.push(format!(
                                    "「{title}」有一个必需依赖只提供了文件名「{name}」，需要另行安装"
                                ));
                            }
                        }
                    }
                }

                stack.push(Work::PlaceFile {
                    project_id,
                    title,
                    project_type: slug.to_string(),
                    version_number: version.version_number,
                    file,
                    is_root,
                });
                for (dep_id, dep_version) in required.into_iter().rev() {
                    stack.push(Work::Expand {
                        project_id: dep_id,
                        pinned: dep_version,
                        depth: depth + 1,
                        is_root: false,
                    });
                }
            }
            Work::PlaceFile {
                project_id,
                title,
                project_type,
                version_number,
                file,
                is_root,
            } => {
                let relative_dir = content_dir(&project_type)?.to_string();
                let record = place_remote_file(
                    client,
                    Path::new(&profile.game_dir),
                    &relative_dir,
                    &project_id,
                    &title,
                    &project_type,
                    &version_number,
                    &file,
                )
                .await?;
                installed.push(record);
                if is_root {
                    push_content_hint(&mut warnings, &project_type, profile);
                }
            }
            Work::PlacePack {
                title,
                project_id,
                version,
            } => {
                let pack_installed = install_mrpack(
                    client,
                    profile,
                    cache_dir,
                    &title,
                    &project_id,
                    &version,
                    &mut warnings,
                )
                .await?;
                installed.extend(pack_installed);
                warnings.push("整合包中的文件已放入当前实例。实例自身的加载器版本保持不变".into());
            }
        }
    }

    if root_title.is_empty() {
        root_title = project_id.to_string();
    }

    Ok(ImportMarketplaceResult {
        instance_id: profile.id.clone(),
        instance_name: profile.name.clone(),
        project_title: root_title,
        installed,
        warnings,
    })
}

fn build_search_facets(
    project_type: Option<&str>,
    loader: Option<&str>,
    game_version: Option<&str>,
) -> Result<Vec<Vec<String>>, String> {
    let mut facets = Vec::new();
    if let Some(project_type) = project_type {
        if !PROJECT_TYPES.contains(&project_type) {
            return Err("不支持的项目类型".into());
        }
        facets.push(vec![format!("project_type:{project_type}")]);
    }
    let loader_applies = !matches!(project_type, Some("shader" | "resourcepack" | "datapack"));
    if loader_applies {
        if let Some(loader) = loader {
            if !LOADERS.contains(&loader) {
                return Err("不支持的模组加载器".into());
            }
            let group = if loader == "quilt" {
                vec![
                    "categories:quilt".to_string(),
                    "categories:fabric".to_string(),
                ]
            } else {
                vec![format!("categories:{loader}")]
            };
            facets.push(group);
        }
    }
    if let Some(game_version) = game_version {
        if !valid_version_token(game_version) {
            return Err("游戏版本号无效".into());
        }
        facets.push(vec![format!("versions:{game_version}")]);
    }
    Ok(facets)
}

async fn resolve_version(
    modrinth: &ferinth::Ferinth<()>,
    project_id: &str,
    pinned: Option<&str>,
    profile: &InstanceProfile,
    project_type: &str,
    title: &str,
    warnings: &mut Vec<String>,
) -> Result<Version, String> {
    if let Some(pinned) = pinned.filter(|id| !id.is_empty()) {
        match modrinth.version_get(pinned).await {
            Ok(version) if version_matches(&version, profile, project_type) => return Ok(version),
            Ok(version) => warnings.push(format!(
                "「{title}」指定的依赖版本 {} 与当前实例不兼容，已改用其他兼容版本",
                version.version_number
            )),
            Err(err) => warnings.push(format!(
                "「{title}」的指定依赖版本无法读取（{}），已改用其他兼容版本",
                map_ferinth_error(err)
            )),
        }
    }

    let versions = modrinth
        .version_list(project_id)
        .await
        .map_err(map_ferinth_error)?;
    select_version(versions, profile, project_type, title)
}

fn select_version(
    mut versions: Vec<Version>,
    profile: &InstanceProfile,
    project_type: &str,
    title: &str,
) -> Result<Version, String> {
    versions.retain(|version| version_matches(version, profile, project_type));
    if versions.is_empty() {
        let target = if project_type == "mod" || project_type == "modpack" {
            format!(
                "Minecraft {} / {}",
                profile.minecraft_version,
                loader_name(profile.loader)
            )
        } else {
            format!("Minecraft {}", profile.minecraft_version)
        };
        return Err(format!("「{title}」没有适用于{target}的可安装版本"));
    }
    versions.sort_by_key(version_preference);
    Ok(versions.remove(0))
}

fn version_matches(version: &Version, profile: &InstanceProfile, project_type: &str) -> bool {
    if !status_installable(version.status) {
        return false;
    }
    if !version
        .game_versions
        .iter()
        .any(|game| game == &profile.minecraft_version)
    {
        return false;
    }
    if !loader_compatible(profile.loader, project_type, &version.loaders) {
        return false;
    }
    select_primary_file(&version.files).is_ok()
}

fn status_installable(status: Option<Status>) -> bool {
    !matches!(
        status,
        Some(Status::Archived | Status::Draft | Status::Unknown)
    )
}

fn version_preference(version: &Version) -> (u8, u8) {
    let channel = match version.version_type {
        VersionType::Release => "release",
        VersionType::Beta => "beta",
        VersionType::Alpha => "alpha",
    };
    preference_key(version.featured, channel)
}

fn preference_key(featured: bool, channel: &str) -> (u8, u8) {
    let channel_rank = match channel {
        "release" => 0,
        "beta" => 1,
        _ => 2,
    };
    (u8::from(!featured), channel_rank)
}

fn loader_compatible(loader: ModLoader, project_type: &str, version_loaders: &[String]) -> bool {
    if project_type != "mod" && project_type != "modpack" {
        return true;
    }
    match loader {
        ModLoader::Vanilla => false,
        ModLoader::Fabric => has_loader(version_loaders, &["fabric"]),
        ModLoader::Quilt => has_loader(version_loaders, &["quilt", "fabric"]),
        ModLoader::Forge => has_loader(version_loaders, &["forge"]),
        ModLoader::Neoforge => has_loader(version_loaders, &["neoforge"]),
    }
}

fn has_loader(version_loaders: &[String], accepted: &[&str]) -> bool {
    version_loaders.iter().any(|loader| {
        accepted
            .iter()
            .any(|expected| loader.eq_ignore_ascii_case(expected))
    })
}

fn select_primary_file(
    files: &[ferinth::structures::version::VersionFile],
) -> Result<RemoteFile, String> {
    let candidates: Vec<_> = files
        .iter()
        .filter(|file| !is_auxiliary_file(file))
        .collect();
    if candidates.is_empty() {
        return Err("该版本没有可安装的主文件".into());
    }
    let chosen = candidates
        .iter()
        .copied()
        .find(|file| file.primary)
        .unwrap_or(candidates[0]);
    let sha1 = nonempty(&chosen.hashes.sha1).map(str::to_string);
    let sha512 = nonempty(&chosen.hashes.sha512).map(str::to_string);
    if sha1.is_none() && sha512.is_none() {
        return Err("版本文件缺少校验值".into());
    }
    Ok(RemoteFile {
        filename: sanitize_filename(&chosen.filename)?,
        url: chosen.url.to_string(),
        sha1,
        sha512,
    })
}

fn is_auxiliary_file(file: &ferinth::structures::version::VersionFile) -> bool {
    matches!(
        file.file_type,
        Some(
            AdditionalFileType::SourcesJar
                | AdditionalFileType::DevJar
                | AdditionalFileType::JavadocJar
                | AdditionalFileType::Signature
        )
    )
}

pub(crate) async fn place_remote_file(
    client: &reqwest::Client,
    game_dir: &Path,
    relative_dir: &str,
    project_id: &str,
    title: &str,
    project_type: &str,
    version_number: &str,
    file: &RemoteFile,
) -> Result<InstalledMarketplaceFile, String> {
    let filename = sanitize_filename(&file.filename)?;
    let dest = join_inside(game_dir, &PathBuf::from(relative_dir))?.join(&filename);
    let skipped_existing = existing_is_same(&dest, file);
    if !skipped_existing {
        let bytes = download_bytes(
            client,
            &[file.url.clone()],
            file.sha1.as_deref(),
            file.sha512.as_deref(),
            MAX_FILE_BYTES,
        )
        .await?;
        write_replacing(&dest, &bytes).await?;
    }
    Ok(InstalledMarketplaceFile {
        project_id: project_id.to_string(),
        title: title.to_string(),
        project_type: project_type.to_string(),
        version_number: version_number.to_string(),
        filename,
        relative_dir: relative_dir.to_string(),
        skipped_existing,
    })
}

async fn install_mrpack(
    client: &reqwest::Client,
    profile: &InstanceProfile,
    cache_dir: &Path,
    title: &str,
    project_id: &str,
    version: &Version,
    warnings: &mut Vec<String>,
) -> Result<Vec<InstalledMarketplaceFile>, String> {
    let file = select_primary_file(&version.files)?;
    let bytes = download_bytes(
        client,
        &[file.url],
        file.sha1.as_deref(),
        file.sha512.as_deref(),
        MAX_PACK_BYTES,
    )
    .await?;
    tokio::fs::create_dir_all(cache_dir)
        .await
        .map_err(|e| format!("无法创建缓存目录：{e}"))?;
    let pack_path = cache_dir.join(format!("{project_id}-{}.mrpack", version.id));
    write_replacing(&pack_path, &bytes).await?;
    let _temp = TempFile(pack_path.clone());

    let index = read_mrpack_index(&pack_path)?;
    warnings.extend(assert_pack_compatible(&index, profile)?);
    if index.files.len() > MAX_PACK_FILES {
        return Err("整合包文件数量超出限制".into());
    }

    let game_dir = PathBuf::from(&profile.game_dir);
    let mut installed = Vec::new();
    let mut optional_skipped = 0usize;
    let mut total_bytes = 0u64;

    for pack_file in &index.files {
        match client_install_mode(pack_file.env.as_ref().and_then(|env| env.client.as_deref())) {
            ClientMode::Skip => continue,
            ClientMode::Optional => {
                optional_skipped += 1;
                continue;
            }
            ClientMode::Required => {}
        }
        if let Some(size) = pack_file.file_size {
            if size > MAX_FILE_BYTES as u64 {
                return Err(format!("整合包文件过大：{}", pack_file.path));
            }
        }
        let rel = normalize_relative_path(&pack_file.path)?;
        let filename = rel
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| format!("整合包路径无效：{}", pack_file.path))?
            .to_string();
        let parent = rel.parent().unwrap_or(Path::new(""));
        let relative_dir = parent.to_string_lossy().replace('\\', "/");
        let sha1 = pack_file
            .hashes
            .get("sha1")
            .map(|s| s.as_str())
            .and_then(nonempty)
            .map(str::to_string);
        let sha512 = pack_file
            .hashes
            .get("sha512")
            .map(|s| s.as_str())
            .and_then(nonempty)
            .map(str::to_string);
        if sha1.is_none() && sha512.is_none() {
            return Err(format!("整合包文件缺少校验值：{}", pack_file.path));
        }
        let remote = RemoteFile {
            filename,
            url: String::new(),
            sha1,
            sha512,
        };
        let dest = join_inside(&game_dir, &rel)?;
        if existing_is_same(&dest, &remote) {
            installed.push(InstalledMarketplaceFile {
                project_id: project_id.to_string(),
                title: title.to_string(),
                project_type: "modpack".into(),
                version_number: version.version_number.clone(),
                filename: remote.filename,
                relative_dir,
                skipped_existing: true,
            });
            continue;
        }
        let payload = download_bytes(
            client,
            &pack_file.downloads,
            remote.sha1.as_deref(),
            remote.sha512.as_deref(),
            MAX_FILE_BYTES,
        )
        .await
        .map_err(|err| format!("下载「{}」失败：{err}", pack_file.path))?;
        total_bytes += payload.len() as u64;
        if total_bytes > MAX_PACK_TOTAL {
            return Err("整合包总体积超出限制".into());
        }
        write_replacing(&dest, &payload).await?;
        installed.push(InstalledMarketplaceFile {
            project_id: project_id.to_string(),
            title: title.to_string(),
            project_type: "modpack".into(),
            version_number: version.version_number.clone(),
            filename: remote.filename,
            relative_dir,
            skipped_existing: false,
        });
    }

    if optional_skipped > 0 {
        warnings.push(format!("已跳过 {optional_skipped} 个可选整合包文件"));
    }

    let override_count = extract_override_prefixes(&pack_path, &game_dir)?;
    if override_count > 0 {
        warnings.push(format!("已写入 {override_count} 个整合包覆盖文件"));
    }
    Ok(installed)
}

fn read_mrpack_index(path: &Path) -> Result<MrIndex, String> {
    let file = std::fs::File::open(path).map_err(|e| format!("无法打开整合包：{e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| "无法读取整合包压缩内容".to_string())?;
    let mut index = archive
        .by_name("modrinth.index.json")
        .map_err(|_| "这不是 Modrinth 整合包（缺少 modrinth.index.json）".to_string())?;
    if index.size() > 8 * 1024 * 1024 {
        return Err("整合包索引过大".into());
    }
    let mut raw = String::new();
    index
        .read_to_string(&mut raw)
        .map_err(|_| "无法读取整合包索引".to_string())?;
    let parsed: MrIndex =
        serde_json::from_str(&raw).map_err(|_| "整合包索引格式无法识别".to_string())?;
    if parsed.format_version != 1 {
        return Err("目前只能安装格式版本为 1 的 Modrinth 整合包".into());
    }
    Ok(parsed)
}

fn extract_override_prefixes(pack_path: &Path, game_dir: &Path) -> Result<usize, String> {
    let mut count = extract_overrides(pack_path, game_dir, "overrides/")?;
    count += extract_overrides(pack_path, game_dir, "client-overrides/")?;
    Ok(count)
}

pub(crate) fn extract_overrides(
    pack_path: &Path,
    game_dir: &Path,
    prefix: &str,
) -> Result<usize, String> {
    let file = std::fs::File::open(pack_path).map_err(|e| format!("无法打开整合包：{e}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| "无法读取整合包压缩内容".to_string())?;
    let mut count = 0usize;
    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|_| "无法读取整合包中的文件".to_string())?;
        if entry.is_dir() || entry.is_symlink() {
            continue;
        }
        let name = entry.name().replace('\\', "/");
        let Some(rest) = name.strip_prefix(prefix) else {
            continue;
        };
        if rest.is_empty() {
            continue;
        }
        if entry.size() > MAX_FILE_BYTES as u64 {
            return Err(format!("整合包覆盖文件过大：{rest}"));
        }
        let rel = normalize_relative_path(rest)?;
        let dest = join_inside(game_dir, &rel)?;
        let mut buf = Vec::new();
        entry
            .read_to_end(&mut buf)
            .map_err(|_| format!("无法解压覆盖文件：{rest}"))?;
        if buf.len() > MAX_FILE_BYTES {
            return Err(format!("整合包覆盖文件过大：{rest}"));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("无法创建目录：{e}"))?;
        }
        let mut output =
            std::fs::File::create(&dest).map_err(|e| format!("无法写入覆盖文件：{e}"))?;
        output
            .write_all(&buf)
            .map_err(|e| format!("无法写入覆盖文件：{e}"))?;
        count += 1;
    }
    Ok(count)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ClientMode {
    Required,
    Optional,
    Skip,
}

fn client_install_mode(client: Option<&str>) -> ClientMode {
    match client.map(|value| value.to_ascii_lowercase()).as_deref() {
        Some("unsupported") => ClientMode::Skip,
        Some("optional") => ClientMode::Optional,
        _ => ClientMode::Required,
    }
}

fn assert_pack_compatible(
    index: &MrIndex,
    profile: &InstanceProfile,
) -> Result<Vec<String>, String> {
    let mut warnings = Vec::new();
    let minecraft = index
        .dependencies
        .get("minecraft")
        .cloned()
        .or_else(|| index.version_id.clone());
    if let Some(minecraft) = minecraft {
        if minecraft != profile.minecraft_version {
            return Err(format!(
                "整合包适用于 Minecraft {minecraft}，当前实例是 {}",
                profile.minecraft_version
            ));
        }
    } else {
        warnings.push("整合包未声明 Minecraft 版本，已按当前实例目录安装".into());
    }

    let fabric = index.dependencies.contains_key("fabric-loader");
    let quilt = index.dependencies.contains_key("quilt-loader");
    let forge = index.dependencies.contains_key("forge");
    let neoforge = index.dependencies.contains_key("neoforge");
    let any_loader = fabric || quilt || forge || neoforge;
    if !any_loader {
        warnings.push("整合包未声明模组加载器，已把文件放入当前实例".into());
        return Ok(warnings);
    }

    let matches = match profile.loader {
        ModLoader::Fabric => fabric && !quilt && !forge && !neoforge,
        ModLoader::Quilt => (quilt || fabric) && !forge && !neoforge,
        ModLoader::Forge => forge && !fabric && !quilt && !neoforge,
        ModLoader::Neoforge => neoforge && !fabric && !quilt && !forge,
        ModLoader::Vanilla => false,
    };
    if !matches {
        return Err(format!(
            "整合包的加载器与实例「{}」（{}）不一致",
            profile.name,
            loader_name(profile.loader)
        ));
    }
    if profile.loader == ModLoader::Quilt && fabric && !quilt {
        warnings.push("整合包声明的是 Fabric 加载器，已安装到 Quilt 实例".into());
    }
    Ok(warnings)
}

pub(crate) async fn download_bytes(
    client: &reqwest::Client,
    urls: &[String],
    sha1: Option<&str>,
    sha512: Option<&str>,
    max_bytes: usize,
) -> Result<Vec<u8>, String> {
    if urls.is_empty() {
        return Err("没有可用的下载地址".into());
    }
    let mut last_error = "下载失败".to_string();
    for raw in urls {
        if let Err(err) = ensure_public_https(raw) {
            last_error = err;
            continue;
        }
        let response = match client
            .get(raw)
            .header(reqwest::header::USER_AGENT, USER_AGENT)
            .timeout(std::time::Duration::from_secs(300))
            .send()
            .await
        {
            Ok(response) => response,
            Err(err) => {
                last_error = format!("无法连接下载地址：{err}");
                continue;
            }
        };
        if let Err(err) = ensure_public_https(response.url().as_str()) {
            last_error = err;
            continue;
        }
        if !response.status().is_success() {
            last_error = format!("下载失败（HTTP {}）", response.status());
            continue;
        }
        if response
            .content_length()
            .is_some_and(|len| len > max_bytes as u64)
        {
            last_error = "文件超过大小限制".into();
            continue;
        }
        let bytes = match response.bytes().await {
            Ok(bytes) => bytes,
            Err(err) => {
                last_error = format!("下载中断：{err}");
                continue;
            }
        };
        if bytes.len() > max_bytes {
            last_error = "文件超过大小限制".into();
            continue;
        }
        if let Some(expected) = sha1 {
            if !sha1_hex(&bytes).eq_ignore_ascii_case(expected) {
                last_error = "文件校验失败（SHA-1 不一致）".into();
                continue;
            }
        } else if let Some(expected) = sha512 {
            if !sha512_hex(&bytes).eq_ignore_ascii_case(expected) {
                last_error = "文件校验失败（SHA-512 不一致）".into();
                continue;
            }
        }
        return Ok(bytes.to_vec());
    }
    Err(last_error)
}

pub(crate) async fn write_replacing(dest: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|e| format!("无法创建目录：{e}"))?;
    }
    let tmp = dest.with_extension("tmclpart");
    if let Err(err) = tokio::fs::write(&tmp, bytes).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(format!("无法写入文件：{err}"));
    }
    if dest.exists() {
        if let Err(err) = tokio::fs::remove_file(dest).await {
            let _ = tokio::fs::remove_file(&tmp).await;
            return Err(format!("无法替换已有文件：{err}"));
        }
    }
    if let Err(err) = tokio::fs::rename(&tmp, dest).await {
        let _ = tokio::fs::remove_file(&tmp).await;
        return Err(format!("无法保存文件：{err}"));
    }
    Ok(())
}

fn existing_is_same(path: &Path, file: &RemoteFile) -> bool {
    if !path.is_file() {
        return false;
    }
    if let Some(expected) = &file.sha1 {
        return hash_file_sha1(path)
            .ok()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(expected));
    }
    if let Some(expected) = &file.sha512 {
        return hash_file_sha512(path)
            .ok()
            .is_some_and(|actual| actual.eq_ignore_ascii_case(expected));
    }
    false
}

fn hash_file_sha1(path: &Path) -> Result<String, String> {
    hash_file(path, true)
}

fn hash_file_sha512(path: &Path) -> Result<String, String> {
    hash_file(path, false)
}

fn hash_file(path: &Path, sha1_alg: bool) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|e| format!("无法读取已有文件：{e}"))?;
    let mut buf = [0u8; 64 * 1024];
    if sha1_alg {
        use sha1::Digest;
        let mut hasher = sha1::Sha1::new();
        loop {
            let read = file
                .read(&mut buf)
                .map_err(|e| format!("读取文件失败：{e}"))?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
        }
        Ok(hex::encode(hasher.finalize()))
    } else {
        use sha2::Digest;
        let mut hasher = sha2::Sha512::new();
        loop {
            let read = file
                .read(&mut buf)
                .map_err(|e| format!("读取文件失败：{e}"))?;
            if read == 0 {
                break;
            }
            hasher.update(&buf[..read]);
        }
        Ok(hex::encode(hasher.finalize()))
    }
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::Digest;
    hex::encode(<sha1::Sha1 as Digest>::digest(bytes))
}

fn sha512_hex(bytes: &[u8]) -> String {
    use sha2::Digest;
    hex::encode(<sha2::Sha512 as Digest>::digest(bytes))
}

fn ensure_public_https(raw: &str) -> Result<(), String> {
    let url = url::Url::parse(raw).map_err(|_| "下载地址无效".to_string())?;
    if url.scheme() != "https" {
        return Err("下载地址必须使用 HTTPS".into());
    }
    match url.host() {
        Some(Host::Domain(domain)) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            if domain == "localhost" || domain.ends_with(".localhost") || domain.ends_with(".local")
            {
                return Err("拒绝本地下载地址".into());
            }
            Ok(())
        }
        Some(Host::Ipv4(ip)) => {
            if is_blocked_ipv4(ip) {
                Err("拒绝内网下载地址".into())
            } else {
                Ok(())
            }
        }
        Some(Host::Ipv6(ip)) => {
            if let Some(mapped) = ip.to_ipv4_mapped() {
                return if is_blocked_ipv4(mapped) {
                    Err("拒绝内网下载地址".into())
                } else {
                    Ok(())
                };
            }
            if ip.is_loopback()
                || ip.is_unspecified()
                || ip.is_unicast_link_local()
                || is_ipv6_ula(ip)
            {
                Err("拒绝内网下载地址".into())
            } else {
                Ok(())
            }
        }
        None => Err("下载地址缺少主机名".into()),
    }
}

fn is_blocked_ipv4(ip: std::net::Ipv4Addr) -> bool {
    ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
}

fn is_ipv6_ula(ip: std::net::Ipv6Addr) -> bool {
    (ip.segments()[0] & 0xfe00) == 0xfc00
}

fn normalize_relative_path(raw: &str) -> Result<PathBuf, String> {
    let raw = raw.trim().trim_start_matches(['/', '\\']);
    if raw.is_empty() {
        return Err("路径为空".into());
    }
    let mut out = PathBuf::new();
    for part in raw.split(['/', '\\']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if invalid_path_component(part) {
            return Err(format!("路径无效：{raw}"));
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        return Err("路径为空".into());
    }
    Ok(out)
}

fn invalid_path_component(part: &str) -> bool {
    part == ".."
        || part.contains(':')
        || part.contains('\0')
        || part
            .chars()
            .any(|ch| matches!(ch, '<' | '>' | '"' | '|' | '?' | '*'))
}

fn join_inside(root: &Path, relative: &Path) -> Result<PathBuf, String> {
    let mut out = root.to_path_buf();
    for component in relative.components() {
        match component {
            Component::Normal(part) => out.push(part),
            _ => return Err("路径超出实例目录".into()),
        }
    }
    Ok(out)
}

fn sanitize_filename(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty()
        || name.len() > 180
        || invalid_path_component(name)
        || name.contains('/')
        || name.contains('\\')
    {
        return Err("文件名无效".into());
    }
    Ok(name.to_string())
}

pub(crate) fn content_dir(project_type: &str) -> Result<&'static str, String> {
    match project_type {
        "mod" => Ok("mods"),
        "shader" => Ok("shaderpacks"),
        "resourcepack" => Ok("resourcepacks"),
        "datapack" => Ok("datapacks"),
        other => Err(format!("无法把此项目类型导入实例（{other}）")),
    }
}

fn project_type_slug(kind: ProjectType) -> &'static str {
    match kind {
        ProjectType::Mod => "mod",
        ProjectType::Modpack => "modpack",
        ProjectType::Resourcepack => "resourcepack",
        ProjectType::Shader => "shader",
        ProjectType::Plugin => "plugin",
        ProjectType::Datapack => "datapack",
        ProjectType::MinecraftJavaServer => "minecraft_java_server",
        ProjectType::Other => "other",
    }
}

pub(crate) fn push_content_hint(
    warnings: &mut Vec<String>,
    project_type: &str,
    profile: &InstanceProfile,
) {
    match project_type {
        "shader" if profile.loader == ModLoader::Vanilla => warnings
            .push("光影包已放入 shaderpacks。原版实例需要 Iris 或 OptiFine 才能启用光影".into()),
        "shader" => {
            warnings.push("光影包已放入 shaderpacks，进入游戏后在视频设置中选用".into());
        }
        "resourcepack" => {
            warnings.push("材质包已放入 resourcepacks，进入游戏后在资源包界面启用".into());
        }
        "datapack" => {
            warnings.push("数据包已放入实例的 datapacks 目录。创建或编辑世界时从该目录选用".into())
        }
        _ => {}
    }
}

fn loader_name(loader: ModLoader) -> &'static str {
    match loader {
        ModLoader::Vanilla => "原版",
        ModLoader::Fabric => "Fabric",
        ModLoader::Quilt => "Quilt",
        ModLoader::Forge => "Forge",
        ModLoader::Neoforge => "NeoForge",
    }
}

fn map_ferinth_error(err: ferinth::Error) -> String {
    let text = err.to_string();
    if text.to_ascii_lowercase().contains("rate") {
        "Modrinth 请求过于频繁，请稍后再试".into()
    } else if text.contains("Invalid Modrinth ID") {
        "项目 ID 无效".into()
    } else {
        format!("Modrinth：{text}")
    }
}

fn clean_query(raw: &str) -> String {
    raw.trim()
        .chars()
        .filter(|ch| !ch.is_control())
        .take(80)
        .collect()
}

fn blank_to_none(value: Option<String>) -> Option<String> {
    value.and_then(|text| {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() || trimmed == "all" || trimmed == "any" {
            None
        } else {
            Some(trimmed)
        }
    })
}

fn valid_version_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+'))
}

fn nonempty(value: &str) -> Option<&str> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::ModLoader;

    fn profile(loader: ModLoader, version: &str) -> InstanceProfile {
        InstanceProfile {
            id: "id".into(),
            name: "测试实例".into(),
            minecraft_version: version.into(),
            loader,
            loader_version: String::new(),
            memory_mb: 2048,
            java_path: None,
            game_dir: "C:/tmcl/instance".into(),
            created_at: 0,
        }
    }

    fn index(minecraft: &str, loaders: &[(&str, &str)]) -> MrIndex {
        MrIndex {
            format_version: 1,
            version_id: Some(minecraft.into()),
            dependencies: loaders
                .iter()
                .map(|(key, value)| ((*key).to_string(), (*value).to_string()))
                .chain(std::iter::once(("minecraft".into(), minecraft.into())))
                .collect(),
            files: Vec::new(),
        }
    }

    #[test]
    fn facets_cover_type_loader_and_version() {
        let facets = build_search_facets(Some("mod"), Some("quilt"), Some("1.21.4")).unwrap();
        assert_eq!(
            facets,
            vec![
                vec!["project_type:mod".to_string()],
                vec![
                    "categories:quilt".to_string(),
                    "categories:fabric".to_string()
                ],
                vec!["versions:1.21.4".to_string()],
            ]
        );
    }

    #[test]
    fn shader_facets_skip_loader() {
        let facets = build_search_facets(Some("shader"), Some("fabric"), Some("1.21.1")).unwrap();
        assert_eq!(
            facets,
            vec![
                vec!["project_type:shader".to_string()],
                vec!["versions:1.21.1".to_string()],
            ]
        );
    }

    #[test]
    fn invalid_version_token_is_rejected() {
        assert!(build_search_facets(Some("mod"), None, Some("1.21\"")).is_err());
    }

    #[test]
    fn featured_release_ranks_ahead_of_beta() {
        assert!(preference_key(true, "release") < preference_key(false, "release"));
        assert!(preference_key(false, "release") < preference_key(false, "beta"));
    }

    #[test]
    fn quilt_accepts_fabric_mod_loaders() {
        let loaders = vec!["fabric".to_string()];
        assert!(loader_compatible(ModLoader::Quilt, "mod", &loaders));
        assert!(!loader_compatible(ModLoader::Forge, "mod", &loaders));
        assert!(loader_compatible(ModLoader::Vanilla, "shader", &loaders));
    }

    #[test]
    fn relative_paths_reject_traversal() {
        assert!(normalize_relative_path("mods/sodium.jar").is_ok());
        assert!(normalize_relative_path(r"mods\sodium.jar").is_ok());
        assert!(normalize_relative_path("../secrets.jar").is_err());
        assert!(normalize_relative_path("mods/../../outside.jar").is_err());
        assert!(normalize_relative_path("C:/Windows/system.ini").is_err());
    }

    #[test]
    fn content_directories_match_project_types() {
        assert_eq!(content_dir("mod").unwrap(), "mods");
        assert_eq!(content_dir("shader").unwrap(), "shaderpacks");
        assert_eq!(content_dir("resourcepack").unwrap(), "resourcepacks");
        assert_eq!(content_dir("datapack").unwrap(), "datapacks");
    }

    #[test]
    fn download_urls_block_plaintext_and_private_hosts() {
        assert!(ensure_public_https("https://cdn.modrinth.com/data/a/file.jar").is_ok());
        assert!(ensure_public_https("http://cdn.modrinth.com/file.jar").is_err());
        assert!(ensure_public_https("https://127.0.0.1/file.jar").is_err());
        assert!(ensure_public_https("https://192.168.1.8/file.jar").is_err());
        assert!(ensure_public_https("https://localhost/file.jar").is_err());
        assert!(ensure_public_https("https://[::1]/file.jar").is_err());
    }

    #[test]
    fn optional_pack_files_are_not_required() {
        assert_eq!(client_install_mode(Some("optional")), ClientMode::Optional);
        assert_eq!(client_install_mode(Some("unsupported")), ClientMode::Skip);
        assert_eq!(client_install_mode(Some("required")), ClientMode::Required);
        assert_eq!(client_install_mode(None), ClientMode::Required);
    }

    #[test]
    fn pack_loader_must_match_instance() {
        let fabric = index("1.21.4", &[("fabric-loader", "0.16.10")]);
        assert!(assert_pack_compatible(&fabric, &profile(ModLoader::Fabric, "1.21.4")).is_ok());
        assert!(assert_pack_compatible(&fabric, &profile(ModLoader::Forge, "1.21.4")).is_err());
        assert!(assert_pack_compatible(&fabric, &profile(ModLoader::Fabric, "1.20.1")).is_err());
        let warnings =
            assert_pack_compatible(&fabric, &profile(ModLoader::Quilt, "1.21.4")).unwrap();
        assert!(warnings.iter().any(|warning| warning.contains("Fabric")));
    }

    struct DirCleanup(PathBuf);

    impl Drop for DirCleanup {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
        use std::io::Write;
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        for (name, bytes) in entries {
            writer
                .start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            writer.write_all(bytes).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn client_overrides_replace_shared_pack_files() {
        let root = std::env::temp_dir().join(format!("tmcl-mrpack-ok-{}", std::process::id()));
        let _cleanup = DirCleanup(root.clone());
        let game = root.join("instance");
        std::fs::create_dir_all(&game).unwrap();
        let pack = root.join("pack.mrpack");
        write_zip(
            &pack,
            &[
                (
                    "modrinth.index.json",
                    br#"{"formatVersion":1,"versionId":"1.21.4","dependencies":{"minecraft":"1.21.4","fabric-loader":"0.16.0"},"files":[]}"#,
                ),
                ("overrides/config/hello.txt", b"base"),
                ("client-overrides/config/hello.txt", b"client"),
            ],
        );
        let index = read_mrpack_index(&pack).unwrap();
        assert_eq!(index.version_id.as_deref(), Some("1.21.4"));
        let count = extract_override_prefixes(&pack, &game).unwrap();
        assert_eq!(count, 2);
        let text = std::fs::read_to_string(game.join("config").join("hello.txt")).unwrap();
        assert_eq!(text, "client");
    }

    #[test]
    fn override_paths_cannot_escape_the_instance() {
        let root = std::env::temp_dir().join(format!("tmcl-mrpack-slip-{}", std::process::id()));
        let _cleanup = DirCleanup(root.clone());
        let game = root.join("instance");
        std::fs::create_dir_all(&game).unwrap();
        let pack = root.join("pack.mrpack");
        write_zip(&pack, &[("overrides/../../outside.txt", b"nope")]);
        let error = extract_overrides(&pack, &game, "overrides/").unwrap_err();
        assert!(error.contains("路径"));
        assert!(!root.join("outside.txt").exists());
    }

    #[tokio::test]
    #[ignore = "calls Modrinth"]
    async fn live_search_finds_sodium_and_shaders() {
        let client = reqwest::Client::new();
        let mods = search_marketplace(
            &client,
            MarketplaceSearchRequest {
                query: "sodium".into(),
                project_type: Some("mod".into()),
                loader: Some("fabric".into()),
                game_version: Some("1.21.4".into()),
                sort: "downloads".into(),
                offset: 0,
                limit: 5,
                source: "modrinth".into(),
            },
        )
        .await
        .unwrap();
        assert!(mods.hits.iter().any(|hit| hit.slug == "sodium"));
        assert!(mods.hits.iter().all(|hit| hit.project_type == "mod"));

        let shaders = search_marketplace(
            &client,
            MarketplaceSearchRequest {
                query: "complementary".into(),
                project_type: Some("shader".into()),
                loader: None,
                game_version: Some("1.21.4".into()),
                sort: "downloads".into(),
                offset: 0,
                limit: 5,
                source: "modrinth".into(),
            },
        )
        .await
        .unwrap();
        assert!(shaders.hits.iter().any(|hit| hit.project_type == "shader"));
    }

    #[tokio::test]
    #[ignore = "downloads a Modrinth file"]
    async fn live_import_sodium_into_temp_instance() {
        let root = std::env::temp_dir().join(format!("tmcl-market-{}", std::process::id()));
        let _cleanup = DirCleanup(root.clone());
        let game = root.join("instance");
        let cache = root.join("cache");
        std::fs::create_dir_all(&game).unwrap();
        let modrinth = ferinth::Ferinth::default();
        let client = reqwest::Client::new();
        let mut instance = profile(ModLoader::Fabric, "1.21.4");
        instance.game_dir = game.to_string_lossy().to_string();
        let result = import_marketplace(&modrinth, &client, &instance, &cache, "sodium")
            .await
            .unwrap();
        assert_eq!(result.project_title, "Sodium");
        assert!(
            result
                .installed
                .iter()
                .any(|file| file.relative_dir == "mods")
        );
        assert!(
            std::fs::read_dir(game.join("mods"))
                .unwrap()
                .next()
                .is_some()
        );
    }

    #[tokio::test]
    async fn curseforge_source_is_not_sent_to_modrinth() {
        let client = reqwest::Client::new();
        let error = search_marketplace(
            &client,
            MarketplaceSearchRequest {
                query: String::new(),
                project_type: None,
                loader: None,
                game_version: None,
                sort: "downloads".into(),
                offset: 0,
                limit: 1,
                source: "curseforge".into(),
            },
        )
        .await
        .unwrap_err();
        assert!(error.contains("来源"));
    }
}
