//! CurseForge 模组市场。搜索走 HTTP（furse 没有搜索接口），文件与下载地址走 furse。
//!
//! API 密钥由用户在 CurseForge 控制台自行申请，只写入启动器数据目录，不回传完整密钥。

use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

use furse::structures::file_structs::{
    File as CfFile, FileRelationType, FileReleaseType, FileStatus, HashAlgo,
};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::marketplace::{
    ImportMarketplaceResult, InstalledMarketplaceFile, MAX_DEPTH, MAX_PACK_BYTES, MAX_PACK_FILES,
    MAX_PACK_TOTAL, MAX_PROJECTS, MarketplaceHit, MarketplaceSearchRequest,
    MarketplaceSearchResponse, RemoteFile, content_dir, download_bytes, extract_overrides,
    place_remote_file, push_content_hint, write_replacing,
};
use crate::models::{InstanceProfile, ModLoader};

const API_ROOT: &str = "https://api.curseforge.com/v1/";
const GAME_MINECRAFT: i32 = 432;
const USER_AGENT: &str = concat!(
    "TMCL/",
    env!("CARGO_PKG_VERSION"),
    " (CurseForge API; +https://github.com/Jinzz943/tmcl)"
);

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurseForgeStatus {
    pub configured: bool,
    pub hint: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct KeyFile {
    api_key: String,
}

#[derive(Deserialize)]
struct CfSearchBody {
    data: Vec<CfSearchMod>,
    pagination: CfPage,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfPage {
    #[serde(default)]
    index: i64,
    #[serde(default)]
    page_size: i64,
    #[serde(default)]
    total_count: i64,
}

#[derive(Deserialize)]
struct CfFilePage {
    data: Vec<CfFile>,
    #[serde(default)]
    pagination: Option<CfPage>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfSearchMod {
    id: i32,
    name: String,
    slug: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    download_count: i64,
    #[serde(default)]
    class_id: Option<i32>,
    #[serde(default)]
    authors: Vec<CfAuthor>,
    #[serde(default)]
    logo: Option<CfLogo>,
    #[serde(default)]
    categories: Vec<CfCategory>,
    #[serde(default)]
    latest_files_indexes: Vec<CfFileIndex>,
    #[serde(default)]
    thumbs_up_count: i64,
    #[serde(default)]
    date_modified: String,
}

#[derive(Deserialize)]
struct CfAuthor {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfLogo {
    #[serde(default)]
    thumbnail_url: Option<String>,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct CfCategory {
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfFileIndex {
    #[serde(default)]
    game_version: String,
    #[serde(default)]
    mod_loader: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfManifest {
    manifest_type: String,
    manifest_version: u32,
    minecraft: CfMinecraft,
    #[serde(default)]
    files: Vec<CfManifestFile>,
    #[serde(default = "default_overrides")]
    overrides: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CfMinecraft {
    version: String,
    #[serde(default)]
    mod_loaders: Vec<CfModLoader>,
}

#[derive(Deserialize)]
struct CfModLoader {
    id: String,
}

/// `projectID` / `fileID` 必须保留官方大写 ID，不能按 camelCase 改成 projectId。
#[derive(Deserialize)]
struct CfManifestFile {
    #[serde(rename = "projectID")]
    project_id: i32,
    #[serde(rename = "fileID")]
    file_id: i32,
    #[serde(default = "default_required")]
    required: bool,
}

fn default_overrides() -> String {
    "overrides".to_string()
}

fn default_required() -> bool {
    true
}

enum Work {
    Expand {
        id: i32,
        depth: usize,
        is_root: bool,
    },
    Place {
        project_id: String,
        title: String,
        project_type: String,
        version_number: String,
        file: RemoteFile,
        is_root: bool,
    },
}

struct PackTemp(PathBuf);

impl Drop for PackTemp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn load_api_key(data_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(key_path(data_dir)).ok()?;
    let parsed: KeyFile = serde_json::from_str(&raw).ok()?;
    normalize_api_key(&parsed.api_key).ok()
}

pub fn write_api_key(data_dir: &Path, api_key: &str) -> Result<(), String> {
    let key = normalize_api_key(api_key)?;
    std::fs::create_dir_all(data_dir).map_err(|err| format!("无法创建数据目录：{err}"))?;
    let body = serde_json::to_vec(&KeyFile { api_key: key })
        .map_err(|_| "无法编码 CurseForge API 密钥".to_string())?;
    std::fs::write(key_path(data_dir), body)
        .map_err(|err| format!("无法保存 CurseForge API 密钥：{err}"))
}

pub fn clear_api_key(data_dir: &Path) -> Result<(), String> {
    match std::fs::remove_file(key_path(data_dir)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("无法清除 CurseForge API 密钥：{err}")),
    }
}

pub fn status_of(key: &Option<String>) -> CurseForgeStatus {
    match key
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some(value) => CurseForgeStatus {
            configured: true,
            hint: key_hint(value),
        },
        None => CurseForgeStatus {
            configured: false,
            hint: None,
        },
    }
}

pub fn normalize_api_key(raw: &str) -> Result<String, String> {
    let key = raw.trim();
    if key.is_empty() {
        return Err("请填写 CurseForge API 密钥".into());
    }
    if !acceptable_key(key) {
        return Err("CurseForge API 密钥格式不正确".into());
    }
    Ok(key.to_string())
}

pub async fn validate_api_key(client: &reqwest::Client, api_key: &str) -> Result<(), String> {
    let response = client
        .get(format!("{API_ROOT}games/{GAME_MINECRAFT}"))
        .header("x-api-key", api_key)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "无法连接 CurseForge，密钥尚未保存".to_string())?;
    let status = response.status().as_u16();
    let _ = response.bytes().await;
    match status {
        200 => Ok(()),
        401 | 403 => Err("CurseForge 没有接受这个 API 密钥".into()),
        429 => Err("CurseForge 请求过于频繁，请稍后再试".into()),
        code => Err(format!("无法验证 CurseForge API 密钥（HTTP {code}）")),
    }
}

pub async fn search_curseforge(
    client: &reqwest::Client,
    api_key: &str,
    request: MarketplaceSearchRequest,
) -> Result<MarketplaceSearchResponse, String> {
    let pairs = search_pairs(&request)?;
    let mut url = reqwest::Url::parse(&format!("{API_ROOT}mods/search"))
        .map_err(|_| "无法构造 CurseForge 地址".to_string())?;
    {
        let mut query = url.query_pairs_mut();
        for (key, value) in &pairs {
            query.append_pair(key, value);
        }
    }
    let body: CfSearchBody = cf_json(client, api_key, url).await?;
    let hits = body.data.into_iter().map(map_hit).collect();
    Ok(MarketplaceSearchResponse {
        hits,
        offset: nonneg(body.pagination.index),
        limit: nonneg(body.pagination.page_size),
        total_hits: nonneg(body.pagination.total_count),
    })
}

pub async fn import_project(
    client: &reqwest::Client,
    api_key: &str,
    profile: &InstanceProfile,
    cache_dir: &Path,
    project_id: &str,
) -> Result<ImportMarketplaceResult, String> {
    let id = parse_project_id(project_id)?;
    if profile.game_dir.trim().is_empty() {
        return Err("实例目录无效".into());
    }
    let api = furse::Furse::new(api_key);
    let mut stack = vec![Work::Expand {
        id,
        depth: 0,
        is_root: true,
    }];
    let mut visited = HashSet::new();
    let mut installed = Vec::new();
    let mut warnings = Vec::new();
    let mut root_title = String::new();
    let mut warned_hash = false;

    while let Some(work) = stack.pop() {
        match work {
            Work::Expand { id, depth, is_root } => {
                if !visited.insert(id) {
                    continue;
                }
                if visited.len() > MAX_PROJECTS {
                    return Err("必需依赖过多，已停止自动安装".into());
                }
                if depth > MAX_DEPTH {
                    return Err("依赖层级过深，已停止自动安装".into());
                }
                let project = api.get_mod(id).await.map_err(|err| map_furse(&err))?;
                let kind = project_type_from_class(project.class_id).to_string();
                let title = project.name;
                if is_root {
                    root_title = title.clone();
                }
                if matches!(kind.as_str(), "world" | "other") {
                    return Err(format!("「{title}」不能导入到客户端实例"));
                }
                if kind == "mod" && profile.loader == ModLoader::Vanilla {
                    return Err(format!(
                        "实例「{}」是原版。安装模组需要 Fabric、Quilt、Forge 或 NeoForge 实例",
                        profile.name
                    ));
                }
                if kind == "modpack" {
                    if !is_root {
                        warnings.push(format!("「{title}」是整合包依赖，已跳过"));
                        continue;
                    }
                    let files = install_modpack(
                        client,
                        api_key,
                        &api,
                        profile,
                        cache_dir,
                        id,
                        &title,
                        &mut warnings,
                    )
                    .await?;
                    installed.extend(files);
                    continue;
                }

                let file = choose_file(client, api_key, id, profile, &kind, &title).await?;
                if is_root
                    && profile.loader == ModLoader::Quilt
                    && kind == "mod"
                    && has_exact(&file.game_versions, "Fabric")
                    && !has_exact(&file.game_versions, "Quilt")
                {
                    warnings.push(format!(
                        "「{title}」标明的是 Fabric 文件，已安装到 Quilt 实例"
                    ));
                }
                let mut deps = Vec::new();
                if kind == "mod" {
                    for dep in &file.dependencies {
                        if dep.relation_type == FileRelationType::RequiredDependency
                            && dep.mod_id > 0
                        {
                            deps.push(dep.mod_id);
                        }
                    }
                }
                let remote = remote_file(&api, &file).await?;
                if remote.sha1.is_none() && !warned_hash {
                    warnings.push("有的文件只提供了 MD5，安装时未做 SHA-1 校验".into());
                    warned_hash = true;
                }
                let version_number = if file.display_name.trim().is_empty() {
                    file.file_name.clone()
                } else {
                    file.display_name.clone()
                };
                stack.push(Work::Place {
                    project_id: id.to_string(),
                    title,
                    project_type: kind,
                    version_number,
                    file: remote,
                    is_root,
                });
                for dep_id in deps.into_iter().rev() {
                    stack.push(Work::Expand {
                        id: dep_id,
                        depth: depth + 1,
                        is_root: false,
                    });
                }
            }
            Work::Place {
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

fn search_pairs(request: &MarketplaceSearchRequest) -> Result<Vec<(String, String)>, String> {
    let query = request.query.trim();
    if query.chars().count() > 100 {
        return Err("搜索关键词过长".into());
    }
    let project_type = request
        .project_type
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let loader = request
        .loader
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let game_version = request
        .game_version
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let sort = request.sort.trim().to_ascii_lowercase();
    if !matches!(
        sort.as_str(),
        "relevance" | "downloads" | "follows" | "newest" | "updated"
    ) {
        return Err("不支持的排序方式".into());
    }
    if request.offset > 10_000 {
        return Err("分页偏移过大".into());
    }
    let limit = request.limit.clamp(1, 50);
    let mut pairs = vec![("gameId".to_string(), GAME_MINECRAFT.to_string())];
    if let Some(project_type) = project_type {
        pairs.push(("classId".to_string(), class_id(project_type)?.to_string()));
    }
    if !query.is_empty() {
        pairs.push(("searchFilter".to_string(), query.to_string()));
    }
    pairs.push(("sortField".to_string(), sort_field(&sort)?.to_string()));
    pairs.push(("sortOrder".to_string(), "desc".to_string()));
    let loader_applies = !matches!(project_type, Some("shader" | "resourcepack" | "datapack"));
    if loader_applies {
        if let Some(loader) = loader {
            pairs.push((
                "modLoaderType".to_string(),
                loader_type_code(loader)?.to_string(),
            ));
        }
    }
    if let Some(game_version) = game_version {
        if !valid_version_token(game_version) {
            return Err("游戏版本号无效".into());
        }
        pairs.push(("gameVersion".to_string(), game_version.to_string()));
    }
    pairs.push(("index".to_string(), request.offset.to_string()));
    pairs.push(("pageSize".to_string(), limit.to_string()));
    Ok(pairs)
}

fn class_id(project_type: &str) -> Result<i32, String> {
    match project_type {
        "mod" => Ok(6),
        "resourcepack" => Ok(12),
        "modpack" => Ok(4471),
        "shader" => Ok(6552),
        "datapack" => Ok(6945),
        _ => Err("不支持的项目类型".into()),
    }
}

fn sort_field(sort: &str) -> Result<i32, String> {
    match sort {
        "relevance" => Ok(1),
        "follows" => Ok(2),
        "updated" => Ok(3),
        "downloads" => Ok(6),
        // ModsSearchSortField::ReleasedDate。10 是 FeaturedReleased。
        "newest" => Ok(11),
        _ => Err("不支持的排序方式".into()),
    }
}

fn loader_type_code(loader: &str) -> Result<i32, String> {
    match loader {
        "forge" => Ok(1),
        "fabric" => Ok(4),
        "quilt" => Ok(5),
        "neoforge" => Ok(6),
        _ => Err("不支持的模组加载器".into()),
    }
}

fn loader_type_of(loader: ModLoader) -> Option<i32> {
    match loader {
        ModLoader::Forge => Some(1),
        ModLoader::Fabric => Some(4),
        ModLoader::Quilt => Some(5),
        ModLoader::Neoforge => Some(6),
        ModLoader::Vanilla => None,
    }
}

fn project_type_from_class(class_id: Option<i32>) -> &'static str {
    match class_id {
        Some(6) => "mod",
        Some(12) => "resourcepack",
        Some(4471) => "modpack",
        Some(6552) => "shader",
        Some(6945) => "datapack",
        Some(17) => "world",
        _ => "other",
    }
}

fn map_hit(raw: CfSearchMod) -> MarketplaceHit {
    let mut categories = Vec::new();
    let mut display = Vec::new();
    for category in &raw.categories {
        let slug = category.slug.trim().to_ascii_lowercase();
        if slug.is_empty() || is_class_slug(&slug) {
            continue;
        }
        if !categories.iter().any(|item: &String| item == &slug) {
            categories.push(slug.clone());
        }
        if !is_loader_slug(&slug) && !category.name.trim().is_empty() && display.len() < 4 {
            display.push(category.name.trim().to_string());
        }
    }
    for index in &raw.latest_files_indexes {
        if let Some(code) = index.mod_loader {
            if let Some(slug) = loader_slug(code) {
                if !categories.iter().any(|item| item == slug) {
                    categories.push(slug.to_string());
                }
            }
        }
    }
    let game_versions = minecraft_versions(&raw.latest_files_indexes);
    let latest_version = game_versions.first().cloned().unwrap_or_default();
    let icon_url = raw.logo.as_ref().and_then(|logo| {
        nonempty_owned(logo.thumbnail_url.as_deref())
            .or_else(|| nonempty_owned(logo.url.as_deref()))
    });
    MarketplaceHit {
        project_id: raw.id.to_string(),
        slug: raw.slug,
        title: raw.name,
        description: raw.summary,
        author: raw
            .authors
            .first()
            .map(|author| author.name.clone())
            .unwrap_or_default(),
        project_type: project_type_from_class(raw.class_id).to_string(),
        downloads: nonneg(raw.download_count),
        follows: nonneg(raw.thumbs_up_count),
        icon_url,
        categories,
        display_categories: display,
        game_versions,
        latest_version,
        date_modified: raw.date_modified,
        source: "curseforge".to_string(),
    }
}

async fn choose_file(
    client: &reqwest::Client,
    api_key: &str,
    mod_id: i32,
    profile: &InstanceProfile,
    kind: &str,
    title: &str,
) -> Result<CfFile, String> {
    let loader = if kind == "mod" {
        loader_type_of(profile.loader)
    } else {
        None
    };
    let mut matched = retain_installable(
        list_files(
            client,
            api_key,
            mod_id,
            Some(profile.minecraft_version.as_str()),
            loader,
            4,
        )
        .await?,
        profile,
        kind,
    );
    if matched.is_empty() && loader.is_some() {
        matched = retain_installable(
            list_files(
                client,
                api_key,
                mod_id,
                Some(profile.minecraft_version.as_str()),
                None,
                2,
            )
            .await?,
            profile,
            kind,
        );
    }
    if matched.is_empty() {
        matched = retain_installable(
            list_files(client, api_key, mod_id, None, None, 1).await?,
            profile,
            kind,
        );
    }
    if matched.is_empty() {
        return Err(format!(
            "「{title}」没有适用于 Minecraft {} 的文件",
            profile.minecraft_version
        ));
    }
    matched.sort_by(|left, right| {
        release_rank(left.release_type)
            .cmp(&release_rank(right.release_type))
            .then(right.file_date.cmp(&left.file_date))
    });
    Ok(matched.remove(0))
}

async fn list_files(
    client: &reqwest::Client,
    api_key: &str,
    mod_id: i32,
    game_version: Option<&str>,
    loader: Option<i32>,
    pages: usize,
) -> Result<Vec<CfFile>, String> {
    let mut files = Vec::new();
    let mut index = 0i64;
    for _ in 0..pages {
        let mut url = reqwest::Url::parse(&format!("{API_ROOT}mods/{mod_id}/files"))
            .map_err(|_| "无法构造 CurseForge 地址".to_string())?;
        let loader_code = loader.map(|value| value.to_string());
        let index_text = index.to_string();
        {
            let mut query = url.query_pairs_mut();
            query.append_pair("pageSize", "50");
            query.append_pair("index", &index_text);
            if let Some(game_version) = game_version {
                query.append_pair("gameVersion", game_version);
            }
            if let Some(loader_code) = loader_code.as_deref() {
                query.append_pair("modLoaderType", loader_code);
            }
        }
        let page: CfFilePage = cf_json(client, api_key, url).await?;
        let count = page.data.len() as i64;
        let total = page.pagination.as_ref().map(|item| item.total_count);
        files.extend(page.data);
        if count == 0 || count < 50 || total.is_some_and(|total| index + count >= total) {
            break;
        }
        index += count;
    }
    Ok(files)
}

fn retain_installable(files: Vec<CfFile>, profile: &InstanceProfile, kind: &str) -> Vec<CfFile> {
    files
        .into_iter()
        .filter(|file| file_installable(file, profile, kind))
        .collect()
}

fn file_installable(file: &CfFile, profile: &InstanceProfile, kind: &str) -> bool {
    if !file.is_available
        || file.is_server_pack == Some(true)
        || file.is_early_access_content == Some(true)
    {
        return false;
    }
    if !matches!(
        file.file_status,
        FileStatus::Approved | FileStatus::Released
    ) {
        return false;
    }
    versions_match(
        &file.game_versions,
        &profile.minecraft_version,
        profile.loader,
        kind,
    )
}

fn versions_match(
    game_versions: &[String],
    minecraft_version: &str,
    loader: ModLoader,
    kind: &str,
) -> bool {
    if !game_versions
        .iter()
        .any(|version| version == minecraft_version)
    {
        return false;
    }
    if kind != "mod" {
        return true;
    }
    match loader {
        ModLoader::Vanilla => false,
        ModLoader::Fabric => has_exact(game_versions, "Fabric"),
        ModLoader::Quilt => has_exact(game_versions, "Quilt") || has_exact(game_versions, "Fabric"),
        ModLoader::Forge => has_exact(game_versions, "Forge"),
        ModLoader::Neoforge => has_exact(game_versions, "NeoForge"),
    }
}

fn has_exact(values: &[String], expected: &str) -> bool {
    values
        .iter()
        .any(|value| value.eq_ignore_ascii_case(expected))
}

fn release_rank(kind: FileReleaseType) -> u8 {
    match kind {
        FileReleaseType::Release => 0,
        FileReleaseType::Beta => 1,
        FileReleaseType::Alpha => 2,
    }
}

async fn remote_file(api: &furse::Furse, file: &CfFile) -> Result<RemoteFile, String> {
    let sha1 = file
        .hashes
        .iter()
        .find(|hash| hash.algo == HashAlgo::Sha1)
        .map(|hash| hash.value.trim().to_string())
        .filter(|value| !value.is_empty());
    let url = if let Some(url) = &file.download_url {
        url.to_string()
    } else {
        match api.file_download_url(file.mod_id, file.id).await {
            Ok(url) => url.to_string(),
            Err(err) => {
                let text = err.to_string();
                if text.contains("401") || text.contains("403") || text.contains("404") {
                    return Err(format!(
                        "「{}」的作者未开放第三方下载，无法安装这个文件",
                        file.display_name
                    ));
                }
                return Err(map_furse(&err));
            }
        }
    };
    Ok(RemoteFile {
        filename: file.file_name.clone(),
        url,
        sha1,
        sha512: None,
    })
}

async fn install_modpack(
    client: &reqwest::Client,
    api_key: &str,
    api: &furse::Furse,
    profile: &InstanceProfile,
    cache_dir: &Path,
    project_id: i32,
    title: &str,
    warnings: &mut Vec<String>,
) -> Result<Vec<InstalledMarketplaceFile>, String> {
    let file = choose_file(client, api_key, project_id, profile, "modpack", title).await?;
    let remote = remote_file(api, &file).await?;
    let urls = [remote.url.clone()];
    let bytes = download_bytes(client, &urls, remote.sha1.as_deref(), None, MAX_PACK_BYTES).await?;
    tokio::fs::create_dir_all(cache_dir)
        .await
        .map_err(|err| format!("无法创建缓存目录：{err}"))?;
    let pack_path = cache_dir.join(format!("curseforge-{project_id}-{}.zip", file.id));
    write_replacing(&pack_path, &bytes).await?;
    let _temp = PackTemp(pack_path.clone());
    let manifest = read_manifest(&pack_path)?;
    warnings.extend(check_manifest(&manifest, profile)?);
    let required: Vec<&CfManifestFile> =
        manifest.files.iter().filter(|file| file.required).collect();
    let skipped = manifest.files.len().saturating_sub(required.len());
    if skipped > 0 {
        warnings.push(format!("已跳过 {skipped} 个可选文件"));
    }
    if required.len() > MAX_PACK_FILES {
        return Err("整合包文件数量超出限制".into());
    }
    let mut installed = Vec::new();
    let mut total = 0u64;
    for entry in required {
        let mod_file = api
            .get_mod_file(entry.project_id, entry.file_id)
            .await
            .map_err(|err| map_furse(&err))?;
        if mod_file.file_length < 0 {
            return Err("整合包文件大小无效".into());
        }
        total = total.saturating_add(mod_file.file_length as u64);
        if total > MAX_PACK_TOTAL {
            return Err("整合包总大小超出限制".into());
        }
        let download = remote_file(api, &mod_file).await?;
        let version_number = if mod_file.display_name.trim().is_empty() {
            mod_file.file_name.clone()
        } else {
            mod_file.display_name.clone()
        };
        let dependency_id = entry.project_id.to_string();
        let record = place_remote_file(
            client,
            Path::new(&profile.game_dir),
            "mods",
            &dependency_id,
            &mod_file.display_name,
            "mod",
            &version_number,
            &download,
        )
        .await?;
        installed.push(record);
    }
    if let Some(prefix) = override_prefix(&manifest.overrides)? {
        extract_overrides(&pack_path, Path::new(&profile.game_dir), &prefix)?;
    }
    if installed.is_empty() {
        warnings.push("整合包没有可安装的文件".into());
    }
    warnings.push("整合包中的文件已放入当前实例。实例自身的加载器版本保持不变".into());
    Ok(installed)
}

fn read_manifest(path: &Path) -> Result<CfManifest, String> {
    let file = std::fs::File::open(path).map_err(|err| format!("无法打开整合包：{err}"))?;
    let mut archive =
        zip::ZipArchive::new(file).map_err(|_| "无法读取整合包压缩内容".to_string())?;
    let mut entry = archive
        .by_name("manifest.json")
        .map_err(|_| "这不是可安装的 CurseForge 整合包".to_string())?;
    if entry.size() > 2 * 1024 * 1024 {
        return Err("整合包清单过大".into());
    }
    let mut raw = String::new();
    entry
        .read_to_string(&mut raw)
        .map_err(|_| "无法读取整合包清单".to_string())?;
    serde_json::from_str(&raw).map_err(|_| "整合包清单格式无法识别".to_string())
}

fn check_manifest(manifest: &CfManifest, profile: &InstanceProfile) -> Result<Vec<String>, String> {
    if manifest.manifest_type != "minecraftModpack" || manifest.manifest_version != 1 {
        return Err("目前只能安装 manifestVersion 为 1 的 CurseForge 整合包".into());
    }
    if manifest.minecraft.version != profile.minecraft_version {
        return Err(format!(
            "整合包需要 Minecraft {}，当前实例是 {}",
            manifest.minecraft.version, profile.minecraft_version
        ));
    }
    if profile.loader == ModLoader::Vanilla {
        return Err("这个整合包需要模组加载器，不能装进原版实例".into());
    }
    let families: Vec<&str> = manifest
        .minecraft
        .mod_loaders
        .iter()
        .filter_map(|loader| loader_family(&loader.id))
        .collect();
    if families.is_empty() {
        return Err("整合包没有声明可识别的加载器".into());
    }
    let mut warnings = Vec::new();
    let matches = match profile.loader {
        ModLoader::Fabric => families.contains(&"fabric"),
        ModLoader::Quilt => families.contains(&"quilt") || families.contains(&"fabric"),
        ModLoader::Forge => families.contains(&"forge"),
        ModLoader::Neoforge => families.contains(&"neoforge"),
        ModLoader::Vanilla => false,
    };
    if !matches {
        return Err(format!(
            "整合包的加载器与实例「{}」（{}）不一致",
            profile.name,
            loader_name(profile.loader)
        ));
    }
    if profile.loader == ModLoader::Quilt
        && families.contains(&"fabric")
        && !families.contains(&"quilt")
    {
        warnings.push("整合包声明的是 Fabric 加载器，已安装到 Quilt 实例".into());
    }
    Ok(warnings)
}

fn loader_family(id: &str) -> Option<&'static str> {
    let family = id.split(['-', ' ']).next()?.trim();
    match family.to_ascii_lowercase().as_str() {
        "fabric" => Some("fabric"),
        "quilt" => Some("quilt"),
        "forge" => Some("forge"),
        "neoforge" => Some("neoforge"),
        _ => None,
    }
}

fn override_prefix(raw: &str) -> Result<Option<String>, String> {
    let trimmed = raw.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed == ".."
        || trimmed == "."
        || trimmed.contains(':')
        || trimmed.contains('\0')
    {
        return Err("整合包覆盖目录无效".into());
    }
    Ok(Some(format!("{trimmed}/")))
}

async fn cf_json<T: DeserializeOwned>(
    client: &reqwest::Client,
    api_key: &str,
    url: reqwest::Url,
) -> Result<T, String> {
    let response = client
        .get(url)
        .header("x-api-key", api_key)
        .header(reqwest::header::USER_AGENT, USER_AGENT)
        .timeout(Duration::from_secs(30))
        .send()
        .await
        .map_err(|_| "无法连接 CurseForge".to_string())?;
    let status = response.status().as_u16();
    if status != 200 {
        let _ = response.bytes().await;
        return Err(match status {
            401 | 403 => "CurseForge 没有接受当前 API 密钥".into(),
            404 => "找不到这个 CurseForge 项目".into(),
            429 => "CurseForge 请求过于频繁，请稍后再试".into(),
            code => format!("CurseForge 请求失败（HTTP {code}）"),
        });
    }
    response
        .json()
        .await
        .map_err(|_| "CurseForge 返回的数据无法解析".to_string())
}

fn map_furse(err: &furse::Error) -> String {
    match err {
        furse::Error::ReqwestError(inner) => match inner.status().map(|status| status.as_u16()) {
            Some(401 | 403) => "CurseForge 没有接受当前 API 密钥".into(),
            Some(404) => "找不到这个 CurseForge 项目或文件".into(),
            Some(429) => "CurseForge 请求过于频繁，请稍后再试".into(),
            Some(code) => format!("CurseForge 请求失败（HTTP {code}）"),
            None => "无法连接 CurseForge".into(),
        },
        furse::Error::JsonError(_) => "CurseForge 返回的数据无法解析".into(),
        furse::Error::UrlParseError(_) => "无法构造 CurseForge 地址".into(),
    }
}

fn key_path(data_dir: &Path) -> PathBuf {
    data_dir.join("curseforge.json")
}

fn key_hint(key: &str) -> Option<String> {
    let count = key.chars().count();
    if count < 8 {
        return None;
    }
    Some(key.chars().skip(count - 4).collect())
}

fn acceptable_key(key: &str) -> bool {
    let len = key.chars().count();
    (20..=200).contains(&len) && key.chars().all(|ch| ch.is_ascii_graphic())
}

fn parse_project_id(raw: &str) -> Result<i32, String> {
    let id: i32 = raw.trim().parse().map_err(|_| "CurseForge 项目 ID 无效")?;
    if id <= 0 {
        return Err("CurseForge 项目 ID 无效".into());
    }
    Ok(id)
}

fn minecraft_versions(indexes: &[CfFileIndex]) -> Vec<String> {
    let mut versions = Vec::new();
    for index in indexes {
        if looks_like_game_version(&index.game_version)
            && !versions.iter().any(|item| item == &index.game_version)
        {
            versions.push(index.game_version.clone());
        }
    }
    versions
}

fn looks_like_game_version(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && !is_loader_label(trimmed)
        && trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit())
}

fn is_loader_label(value: &str) -> bool {
    matches!(
        value.to_ascii_lowercase().as_str(),
        "forge" | "fabric" | "quilt" | "neoforge" | "cauldron" | "liteloader" | "java"
    )
}

fn is_loader_slug(slug: &str) -> bool {
    matches!(
        slug,
        "forge" | "fabric" | "quilt" | "neoforge" | "cauldron" | "liteloader"
    )
}

fn is_class_slug(slug: &str) -> bool {
    matches!(
        slug,
        "mc-mods"
            | "mods"
            | "modpacks"
            | "texture-packs"
            | "resource-packs"
            | "shaders"
            | "data-packs"
            | "datapacks"
            | "worlds"
    )
}

fn loader_slug(code: i32) -> Option<&'static str> {
    match code {
        1 => Some("forge"),
        4 => Some("fabric"),
        5 => Some("quilt"),
        6 => Some("neoforge"),
        _ => None,
    }
}

fn nonempty_owned(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn nonneg(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn valid_version_token(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 64
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-' | '+'))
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

#[cfg(test)]
mod tests {
    use super::*;

    fn request(
        project_type: Option<&str>,
        loader: Option<&str>,
        sort: &str,
    ) -> MarketplaceSearchRequest {
        MarketplaceSearchRequest {
            query: "complementary".into(),
            project_type: project_type.map(str::to_string),
            loader: loader.map(str::to_string),
            game_version: Some("1.21.1".into()),
            sort: sort.into(),
            offset: 0,
            limit: 12,
            source: "curseforge".into(),
        }
    }

    fn pair<'a>(pairs: &'a [(String, String)], key: &str) -> Option<&'a str> {
        pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    #[test]
    fn search_pairs_map_class_sort_and_skip_loader_for_shaders() {
        let shaders = search_pairs(&request(Some("shader"), Some("fabric"), "downloads")).unwrap();
        assert_eq!(pair(&shaders, "classId"), Some("6552"));
        assert_eq!(pair(&shaders, "sortField"), Some("6"));
        assert_eq!(pair(&shaders, "gameVersion"), Some("1.21.1"));
        assert!(pair(&shaders, "modLoaderType").is_none());

        let mods = search_pairs(&request(Some("mod"), Some("fabric"), "relevance")).unwrap();
        assert_eq!(pair(&mods, "classId"), Some("6"));
        assert_eq!(pair(&mods, "modLoaderType"), Some("4"));
        assert_eq!(pair(&mods, "sortField"), Some("1"));

        let packs = search_pairs(&request(Some("modpack"), Some("neoforge"), "follows")).unwrap();
        assert_eq!(pair(&packs, "classId"), Some("4471"));
        assert_eq!(pair(&packs, "modLoaderType"), Some("6"));
        assert_eq!(pair(&packs, "sortField"), Some("2"));

        let datapacks = search_pairs(&request(Some("datapack"), None, "updated")).unwrap();
        assert_eq!(pair(&datapacks, "classId"), Some("6945"));
        assert_eq!(pair(&datapacks, "sortField"), Some("3"));
        assert!(pair(&datapacks, "modLoaderType").is_none());

        let resourcepacks =
            search_pairs(&request(Some("resourcepack"), Some("forge"), "downloads")).unwrap();
        assert_eq!(pair(&resourcepacks, "classId"), Some("12"));
        assert!(pair(&resourcepacks, "modLoaderType").is_none());
    }

    #[test]
    fn newest_sort_uses_released_date() {
        let pairs = search_pairs(&request(Some("mod"), Some("quilt"), "newest")).unwrap();
        assert_eq!(pair(&pairs, "sortField"), Some("11"));
        assert_eq!(pair(&pairs, "modLoaderType"), Some("5"));
    }

    #[test]
    fn loader_match_does_not_treat_neoforge_as_forge() {
        let versions = ["1.21.1".to_string(), "NeoForge".to_string()];
        assert!(versions_match(
            &versions,
            "1.21.1",
            ModLoader::Neoforge,
            "mod"
        ));
        assert!(!versions_match(
            &versions,
            "1.21.1",
            ModLoader::Forge,
            "mod"
        ));
        assert!(!versions_match(
            &["1.21.1".into(), "Forge".into()],
            "1.21.1",
            ModLoader::Neoforge,
            "mod"
        ));
        assert!(versions_match(
            &["1.21.1".into(), "Fabric".into()],
            "1.21.1",
            ModLoader::Quilt,
            "mod"
        ));
        assert!(versions_match(
            &["1.21.4".into()],
            "1.21.4",
            ModLoader::Vanilla,
            "shader"
        ));
        assert!(!versions_match(
            &["1.21.4".into(), "Fabric".into()],
            "1.21.4",
            ModLoader::Vanilla,
            "mod"
        ));
    }

    fn profile(loader: ModLoader, version: &str) -> InstanceProfile {
        InstanceProfile {
            id: "i".into(),
            name: "实例".into(),
            minecraft_version: version.into(),
            loader,
            loader_version: String::new(),
            memory_mb: 2048,
            java_path: None,
            game_dir: "game".into(),
            created_at: 0,
        }
    }

    fn manifest_with(version: &str, loader_id: &str) -> CfManifest {
        let raw = format!(
            r#"{{
                "manifestType": "minecraftModpack",
                "manifestVersion": 1,
                "minecraft": {{
                    "version": "{version}",
                    "modLoaders": [{{ "id": "{loader_id}", "primary": true }}]
                }},
                "files": [{{ "projectID": 238222, "fileID": 1, "required": false }}],
                "overrides": "overrides"
            }}"#
        );
        serde_json::from_str(&raw).unwrap()
    }

    #[test]
    fn manifest_keeps_capital_ids_and_checks_loader() {
        let fabric = manifest_with("1.21.1", "fabric-0.16.10");
        assert_eq!(fabric.files[0].project_id, 238222);
        assert_eq!(fabric.files[0].file_id, 1);
        assert!(!fabric.files[0].required);
        assert!(check_manifest(&fabric, &profile(ModLoader::Fabric, "1.21.1")).is_ok());
        assert!(check_manifest(&fabric, &profile(ModLoader::Forge, "1.21.1")).is_err());
        assert!(check_manifest(&fabric, &profile(ModLoader::Vanilla, "1.21.1")).is_err());
        assert!(check_manifest(&fabric, &profile(ModLoader::Fabric, "1.20.1")).is_err());
        let warnings = check_manifest(&fabric, &profile(ModLoader::Quilt, "1.21.1")).unwrap();
        assert!(warnings.iter().any(|warning| warning.contains("Fabric")));

        let neoforge = manifest_with("1.21.1", "neoforge-21.1.80");
        assert!(check_manifest(&neoforge, &profile(ModLoader::Neoforge, "1.21.1")).is_ok());
        assert!(check_manifest(&neoforge, &profile(ModLoader::Forge, "1.21.1")).is_err());
        let forge = manifest_with("1.21.1", "forge-47.3.0");
        assert!(check_manifest(&forge, &profile(ModLoader::Neoforge, "1.21.1")).is_err());
    }

    #[test]
    fn blank_api_key_is_rejected() {
        assert!(normalize_api_key("").is_err());
        assert!(normalize_api_key("   ").is_err());
        assert!(normalize_api_key("short").is_err());
        assert!(normalize_api_key(&"a".repeat(201)).is_err());
        let key = format!("$2a$10${}", "a".repeat(20));
        assert_eq!(normalize_api_key(&format!("  {key}  ")).unwrap(), key);
    }

    #[test]
    fn api_key_roundtrip_does_not_expose_the_secret() {
        let root = std::env::temp_dir().join(format!("tmcl-cf-key-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let key = format!("$2a$10${}", "b".repeat(30));
        write_api_key(&root, &key).unwrap();
        let loaded = load_api_key(&root).unwrap();
        assert_eq!(loaded, key);
        let status = status_of(&Some(loaded));
        assert!(status.configured);
        assert_eq!(status.hint.as_deref(), Some(&key[key.len() - 4..]));
        let rendered = format!("{status:?}");
        assert!(!rendered.contains(&key));
        clear_api_key(&root).unwrap();
        assert!(load_api_key(&root).is_none());
        let _ = std::fs::remove_dir_all(&root);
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
    fn override_file_is_copied_into_the_instance() {
        let root = std::env::temp_dir().join(format!("tmcl-cf-override-{}", std::process::id()));
        let _cleanup = DirCleanup(root.clone());
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("instance");
        std::fs::create_dir_all(&game).unwrap();
        let pack = root.join("pack.zip");
        write_zip(
            &pack,
            &[
                ("manifest.json", b"{}"),
                ("overrides/config/hello.txt", b"ok"),
            ],
        );
        let count = extract_overrides(&pack, &game, "overrides/").unwrap();
        assert_eq!(count, 1);
        let text = std::fs::read_to_string(game.join("config").join("hello.txt")).unwrap();
        assert_eq!(text, "ok");
        assert_eq!(
            override_prefix("overrides").unwrap().as_deref(),
            Some("overrides/")
        );
        assert!(override_prefix("").unwrap().is_none());
        assert!(override_prefix("../escape").is_err());
    }

    #[test]
    fn override_path_cannot_escape_the_instance() {
        let root = std::env::temp_dir().join(format!("tmcl-cf-slip-{}", std::process::id()));
        let _cleanup = DirCleanup(root.clone());
        let _ = std::fs::remove_dir_all(&root);
        let game = root.join("instance");
        std::fs::create_dir_all(&game).unwrap();
        let pack = root.join("pack.zip");
        write_zip(&pack, &[("overrides/../../outside.txt", b"nope")]);
        let error = extract_overrides(&pack, &game, "overrides/").unwrap_err();
        assert!(error.contains("路径"));
        assert!(!root.join("outside.txt").exists());
    }

    #[tokio::test]
    #[ignore = "calls CurseForge"]
    async fn live_search_uses_env_key() {
        let Ok(key) = std::env::var("CURSEFORGE_API_KEY") else {
            return;
        };
        if key.trim().is_empty() {
            return;
        }
        let client = reqwest::Client::new();
        let result = search_curseforge(
            &client,
            key.trim(),
            MarketplaceSearchRequest {
                query: "jei".into(),
                project_type: Some("mod".into()),
                loader: Some("fabric".into()),
                game_version: Some("1.21.1".into()),
                sort: "downloads".into(),
                offset: 0,
                limit: 5,
                source: "curseforge".into(),
            },
        )
        .await
        .unwrap();
        assert!(!result.hits.is_empty());
        assert!(result.hits.iter().all(|hit| hit.source == "curseforge"));
    }
}
