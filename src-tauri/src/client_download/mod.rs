//! Minecraft 客户端下载。
//!
//! 按官方目录把版本 JSON、客户端、当前平台依赖库和资源索引安装到
//! `versions/`、`libraries/` 与 `assets/`。下载源可以是 Mojang 官方源，
//! 也可以是 BMCLAPI 镜像；镜像失败时可以回退官方源。每个文件都校验 SHA-1。

mod fetch;
mod plan;
mod source;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::models::{MinecraftVersionEntry, MinecraftVersionManifest};
use fetch::{ensure_file, is_cancel_error, read_first_ok, CancelToken, FileFetchOutcome};
use plan::{
    build_plan, parse_asset_index, parse_version_document, safe_join, validate_version_id, HostEnv,
    VirtualCopy,
};
use source::{candidate_urls, OFFICIAL_VERSION_MANIFEST};
pub use source::{ClientDownloadConfig, DownloadProviderKind};

const CONFIG_FILE_NAME: &str = "client_download_config.json";
const MARKER_FILE_NAME: &str = ".tmcl-client.json";
const DOWNLOAD_CONCURRENCY: usize = 16;
const MAX_METADATA_BYTES: usize = 64 * 1024 * 1024;
const PROGRESS_EVENT_INTERVAL: Duration = Duration::from_millis(200);

pub type ClientProgressCallback = Arc<dyn Fn(ClientDownloadProgress) + Send + Sync>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ClientDownloadStage {
    Preparing,
    Downloading,
    Finalizing,
    Completed,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClientDownloadProgress {
    pub task_id: String,
    pub version_id: String,
    pub stage: ClientDownloadStage,
    pub current_file: String,
    pub completed_files: u32,
    pub total_files: u32,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub percent: f32,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledClient {
    pub id: String,
    pub client_sha1: String,
    pub client_bytes: u64,
    pub asset_index_id: String,
    pub file_count: u32,
    pub total_bytes: u64,
    pub source: String,
    pub installed_at: u64,
}

#[derive(Debug, Clone)]
pub(crate) struct DirectInstall {
    pub version_id: String,
    pub version_url: String,
    pub version_sha1: String,
    pub host: HostEnv,
    pub asset_base: String,
    pub allow_local_http: bool,
    pub task_id: String,
}

struct ResolvedManifest {
    view: MinecraftVersionManifest,
    entries: HashMap<String, ManifestEntry>,
}

#[derive(Clone)]
struct ManifestEntry {
    url: String,
    sha1: String,
}

#[derive(Deserialize)]
struct ManifestFile {
    latest: ManifestLatest,
    versions: Vec<ManifestVersion>,
}

#[derive(Deserialize)]
struct ManifestLatest {
    release: String,
    snapshot: String,
}

#[derive(Deserialize)]
struct ManifestVersion {
    id: String,
    #[serde(rename = "type")]
    version_type: String,
    url: String,
    #[serde(rename = "releaseTime")]
    release_time: String,
    #[serde(default)]
    sha1: String,
}

struct ProgressState {
    stage: ClientDownloadStage,
    current_file: String,
    message: String,
    completed_files: u32,
    total_files: u32,
    downloaded_bytes: u64,
    total_bytes: u64,
}

#[derive(Clone)]
struct ProgressHub {
    inner: Arc<ProgressInner>,
}

struct ProgressInner {
    task_id: String,
    version_id: String,
    callback: Option<ClientProgressCallback>,
    state: Mutex<ProgressState>,
    last_emit: Mutex<Option<Instant>>,
}

struct TaskRegistration<'a> {
    active: &'a Mutex<HashMap<String, CancelToken>>,
    task_id: String,
}

pub struct ClientDownloadManager {
    minecraft_dir: PathBuf,
    config_path: PathBuf,
    http: reqwest::Client,
    config: Mutex<ClientDownloadConfig>,
    active: Mutex<HashMap<String, CancelToken>>,
}

impl ClientDownloadManager {
    pub fn new(data_dir: PathBuf, minecraft_dir: PathBuf) -> Self {
        let http = reqwest::Client::builder()
            .user_agent(concat!(
                "TMCL/",
                env!("CARGO_PKG_VERSION"),
                " minecraft-client"
            ))
            .connect_timeout(Duration::from_secs(20))
            .pool_max_idle_per_host(DOWNLOAD_CONCURRENCY)
            .build()
            .unwrap_or_else(|_| reqwest::Client::new());
        Self::with_client(data_dir, minecraft_dir, http)
    }

    pub(crate) fn with_client(
        data_dir: PathBuf,
        minecraft_dir: PathBuf,
        http: reqwest::Client,
    ) -> Self {
        let config_path = data_dir.join(CONFIG_FILE_NAME);
        let config = load_config(&config_path);
        Self {
            minecraft_dir,
            config_path,
            http,
            config: Mutex::new(config),
            active: Mutex::new(HashMap::new()),
        }
    }

    pub fn get_config(&self) -> ClientDownloadConfig {
        lock(&self.config).clone()
    }

    pub fn update_config(
        &self,
        config: ClientDownloadConfig,
    ) -> Result<ClientDownloadConfig, String> {
        save_config(&self.config_path, &config)?;
        *lock(&self.config) = config.clone();
        Ok(config)
    }

    pub fn list_installed(&self) -> Vec<InstalledClient> {
        let versions_dir = self.minecraft_dir.join("versions");
        let Ok(entries) = fs::read_dir(&versions_dir) else {
            return Vec::new();
        };
        let mut installed = Vec::new();
        for entry in entries.flatten() {
            let marker_path = entry.path().join(MARKER_FILE_NAME);
            let Ok(raw) = fs::read_to_string(&marker_path) else {
                continue;
            };
            let Ok(marker) = serde_json::from_str::<InstalledClient>(&raw) else {
                continue;
            };
            let jar = entry.path().join(format!("{}.jar", marker.id));
            let Ok(metadata) = fs::metadata(&jar) else {
                continue;
            };
            if marker.client_bytes > 0 && metadata.len() != marker.client_bytes {
                continue;
            }
            installed.push(marker);
        }
        installed.sort_by(|left, right| right.installed_at.cmp(&left.installed_at));
        installed
    }

    pub fn cancel(&self, task_id: &str) -> bool {
        let active = lock(&self.active);
        if let Some(token) = active.get(task_id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    pub async fn fetch_manifest(&self) -> Result<MinecraftVersionManifest, String> {
        let config = self.get_config();
        let resolved = fetch_version_manifest(
            &self.http,
            &config,
            false,
            OFFICIAL_VERSION_MANIFEST,
            &CancelToken::new(),
        )
        .await?;
        Ok(resolved.view)
    }

    pub async fn download_version(
        &self,
        version_id: &str,
        task_id: Option<String>,
        progress: Option<ClientProgressCallback>,
    ) -> Result<InstalledClient, String> {
        validate_version_id(version_id)?;
        let task_id = task_id.unwrap_or_else(|| default_task_id(version_id));
        let cancel = self.reserve_task(&task_id)?;
        let _registration = TaskRegistration::new(&self.active, task_id.clone());
        let hub = ProgressHub::new(task_id, version_id.to_string(), progress);
        let config = self.get_config();
        hub.set_status(
            ClientDownloadStage::Preparing,
            "",
            "正在获取版本清单...",
            true,
        );

        let result = async {
            let manifest = fetch_version_manifest(
                &self.http,
                &config,
                false,
                OFFICIAL_VERSION_MANIFEST,
                &cancel,
            )
            .await?;
            let entry = manifest
                .entries
                .get(version_id)
                .cloned()
                .ok_or_else(|| format!("版本清单中找不到 {version_id}"))?;
            self.install_version(
                DirectInstall {
                    version_id: version_id.to_string(),
                    version_url: entry.url,
                    version_sha1: entry.sha1,
                    host: HostEnv::current(),
                    asset_base: source::ASSET_HOST.to_string(),
                    allow_local_http: false,
                    task_id: String::new(),
                },
                &config,
                &cancel,
                &hub,
            )
            .await
        }
        .await;
        finish_download(&hub, config.provider, result)
    }

    pub(crate) async fn install_for_test(
        &self,
        request: DirectInstall,
        progress: Option<ClientProgressCallback>,
    ) -> Result<InstalledClient, String> {
        validate_version_id(&request.version_id)?;
        let cancel = self.reserve_task(&request.task_id)?;
        let _registration = TaskRegistration::new(&self.active, request.task_id.clone());
        let hub = ProgressHub::new(
            request.task_id.clone(),
            request.version_id.clone(),
            progress,
        );
        let config = self.get_config();
        let result = self.install_version(request, &config, &cancel, &hub).await;
        finish_download(&hub, config.provider, result)
    }

    async fn install_version(
        &self,
        request: DirectInstall,
        config: &ClientDownloadConfig,
        cancel: &CancelToken,
        hub: &ProgressHub,
    ) -> Result<InstalledClient, String> {
        if cancel.is_cancelled() {
            return Err(fetch::CANCEL_ERROR.to_string());
        }
        validate_version_id(&request.version_id)?;
        hub.set_status(
            ClientDownloadStage::Preparing,
            "版本元数据",
            &format!("正在获取 {} 的版本元数据...", request.version_id),
            true,
        );

        let version_dest = safe_join(
            &self.minecraft_dir,
            &format!("versions/{id}/{id}.json", id = request.version_id),
        )?;
        let version_urls = candidate_urls(&request.version_url, config);
        let version_sha1 = optional_sha1(&request.version_sha1)?;
        let version_outcome = ensure_file(
            &self.http,
            &version_urls,
            &version_dest,
            version_sha1.as_deref(),
            cancel,
            request.allow_local_http,
            |delta| hub.add_delta(delta),
        )
        .await?;
        account_file(hub, version_outcome);

        let version_bytes = read_metadata_file(&version_dest).await?;
        let version = parse_version_document(&version_bytes)?;
        if version.id != request.version_id {
            return Err(format!(
                "版本元数据 id 为「{}」，与请求的「{}」不一致",
                version.id, request.version_id
            ));
        }
        validate_version_id(&version.asset_index.id)
            .map_err(|_| format!("资源索引编号无效：{}", version.asset_index.id))?;
        if version.asset_index.size > MAX_METADATA_BYTES as u64 {
            return Err("资源索引体积异常，已拒绝".to_string());
        }

        hub.set_status(
            ClientDownloadStage::Preparing,
            "资源索引",
            "正在获取资源索引...",
            true,
        );
        let index_dest = safe_join(
            &self.minecraft_dir,
            &format!("assets/indexes/{}.json", version.asset_index.id),
        )?;
        let index_urls = candidate_urls(&version.asset_index.url, config);
        let index_sha1 = optional_sha1(&version.asset_index.sha1)?;
        let index_outcome = ensure_file(
            &self.http,
            &index_urls,
            &index_dest,
            index_sha1.as_deref(),
            cancel,
            request.allow_local_http,
            |delta| hub.add_delta(delta),
        )
        .await?;
        account_file(hub, index_outcome);

        let index_bytes = read_metadata_file(&index_dest).await?;
        let asset_index = parse_asset_index(&index_bytes)?;
        let plan = build_plan(
            &version,
            &asset_index,
            &self.minecraft_dir,
            &request.host,
            config,
            &request.asset_base,
        )?;

        let base_bytes = hub.downloaded_bytes();
        let plan_bytes = plan
            .files
            .iter()
            .fold(0u64, |sum, file| sum.saturating_add(file.size));
        let total_files = hub
            .completed_files()
            .saturating_add(plan.files.len() as u32);
        hub.set_totals(total_files, base_bytes.saturating_add(plan_bytes));
        hub.set_status(
            ClientDownloadStage::Downloading,
            "",
            &format!("共 {total_files} 个文件，开始下载 {}", request.version_id),
            true,
        );

        download_files(
            &self.http,
            plan.files.clone(),
            cancel,
            request.allow_local_http,
            hub,
        )
        .await?;

        hub.set_status(
            ClientDownloadStage::Finalizing,
            "",
            "正在整理资源文件...",
            true,
        );
        let copies = plan
            .virtual_copies
            .iter()
            .cloned()
            .chain(plan.resource_copies.iter().cloned())
            .collect::<Vec<_>>();
        tokio::task::spawn_blocking(move || materialize_copies(&copies))
            .await
            .map_err(|err| format!("整理资源文件失败：{err}"))??;

        let jar_path = safe_join(
            &self.minecraft_dir,
            &format!("versions/{id}/{id}.jar", id = request.version_id),
        )?;
        let client_bytes = tokio::fs::metadata(&jar_path)
            .await
            .map_err(|err| format!("客户端文件没有写入磁盘：{err}"))?
            .len();
        let installed = InstalledClient {
            id: request.version_id,
            client_sha1: plan.client_sha1,
            client_bytes,
            asset_index_id: plan.asset_index_id,
            file_count: hub.total_files(),
            total_bytes: hub.total_bytes(),
            source: config.provider.id().to_string(),
            installed_at: unix_secs(),
        };
        let marker = version_dest.with_file_name(MARKER_FILE_NAME);
        let raw = serde_json::to_vec_pretty(&installed)
            .map_err(|err| format!("无法写入安装记录：{err}"))?;
        tokio::fs::write(&marker, raw)
            .await
            .map_err(|err| format!("无法写入安装记录：{err}"))?;
        Ok(installed)
    }

    fn reserve_task(&self, task_id: &str) -> Result<CancelToken, String> {
        if task_id.trim().is_empty() {
            return Err("下载任务编号无效".to_string());
        }
        let mut active = lock(&self.active);
        if !active.is_empty() {
            return Err("已有客户端下载任务正在进行，请等待完成或先取消".to_string());
        }
        let cancel = CancelToken::new();
        active.insert(task_id.to_string(), cancel.clone());
        Ok(cancel)
    }
}

impl<'a> TaskRegistration<'a> {
    fn new(active: &'a Mutex<HashMap<String, CancelToken>>, task_id: String) -> Self {
        Self { active, task_id }
    }
}

impl Drop for TaskRegistration<'_> {
    fn drop(&mut self) {
        lock(self.active).remove(&self.task_id);
    }
}

async fn fetch_version_manifest(
    client: &reqwest::Client,
    config: &ClientDownloadConfig,
    allow_local_http: bool,
    manifest_url: &str,
    cancel: &CancelToken,
) -> Result<ResolvedManifest, String> {
    let urls = candidate_urls(manifest_url, config);
    let bytes = read_first_ok(client, &urls, MAX_METADATA_BYTES, cancel, allow_local_http)
        .await
        .map_err(|err| format!("获取版本清单失败：{err}"))?;
    parse_manifest(&bytes)
}

fn parse_manifest(bytes: &[u8]) -> Result<ResolvedManifest, String> {
    let raw: ManifestFile =
        serde_json::from_slice(bytes).map_err(|err| format!("无法解析版本清单：{err}"))?;
    let mut versions = Vec::with_capacity(raw.versions.len());
    let mut entries = HashMap::new();
    for version in raw.versions {
        if !entries.contains_key(&version.id) {
            entries.insert(
                version.id.clone(),
                ManifestEntry {
                    url: version.url.clone(),
                    sha1: version.sha1,
                },
            );
        }
        versions.push(MinecraftVersionEntry {
            id: version.id,
            version_type: version.version_type,
            url: version.url,
            release_time: version.release_time,
        });
    }
    Ok(ResolvedManifest {
        view: MinecraftVersionManifest {
            latest_release: raw.latest.release,
            latest_snapshot: raw.latest.snapshot,
            versions,
        },
        entries,
    })
}

async fn download_files(
    client: &reqwest::Client,
    files: Vec<plan::PlannedFile>,
    cancel: &CancelToken,
    allow_local_http: bool,
    hub: &ProgressHub,
) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    let semaphore = Arc::new(Semaphore::new(DOWNLOAD_CONCURRENCY));
    let first_error: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
    let mut tasks = JoinSet::new();

    for file in files {
        let semaphore = semaphore.clone();
        let cancel = cancel.clone();
        let client = client.clone();
        let hub = hub.clone();
        let first_error = first_error.clone();
        tasks.spawn(async move {
            let _permit = semaphore
                .acquire_owned()
                .await
                .map_err(|_| "下载调度已关闭".to_string())?;
            if cancel.is_cancelled() {
                return Ok(());
            }
            hub.set_status(
                ClientDownloadStage::Downloading,
                &file.label,
                &format!("正在下载 {}", file.label),
                false,
            );
            let delta_hub = hub.clone();
            let outcome = ensure_file(
                &client,
                &file.urls,
                &file.dest,
                Some(file.sha1.as_str()),
                &cancel,
                allow_local_http,
                |delta| delta_hub.add_delta(delta),
            )
            .await;
            match outcome {
                Ok(FileFetchOutcome::AlreadyPresent { bytes }) => {
                    hub.add_delta(bytes as i64);
                    hub.add_completed(1);
                    Ok(())
                }
                Ok(FileFetchOutcome::Downloaded { .. }) => {
                    hub.add_completed(1);
                    Ok(())
                }
                Err(err) if is_cancel_error(&err) => Ok(()),
                Err(err) => {
                    let message = format!("{}：{err}", file.label);
                    record_error(&first_error, &message);
                    cancel.cancel();
                    Err(message)
                }
            }
        });
    }

    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(Ok(())) => {}
            Ok(Err(err)) => {
                record_error(&first_error, &err);
                cancel.cancel();
            }
            Err(err) => {
                record_error(&first_error, &format!("下载任务异常：{err}"));
                cancel.cancel();
            }
        }
    }

    if let Some(err) = lock(&first_error).clone() {
        return Err(err);
    }
    if cancel.is_cancelled() {
        return Err(fetch::CANCEL_ERROR.to_string());
    }
    Ok(())
}

fn materialize_copies(copies: &[VirtualCopy]) -> Result<(), String> {
    for copy in copies {
        place_copy(&copy.source, &copy.dest)?;
    }
    Ok(())
}

fn place_copy(source: &Path, dest: &Path) -> Result<(), String> {
    if !source.is_file() {
        return Err(format!("缺少资源文件「{}」", source.display()));
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)
            .map_err(|err| format!("无法创建目录「{}」：{err}", parent.display()))?;
    }
    if dest.is_file() {
        let source_len = fs::metadata(source)
            .map_err(|err| format!("无法读取「{}」：{err}", source.display()))?
            .len();
        let dest_len = fs::metadata(dest)
            .map_err(|err| format!("无法读取「{}」：{err}", dest.display()))?
            .len();
        if source_len == dest_len {
            return Ok(());
        }
        fs::remove_file(dest)
            .map_err(|err| format!("无法更新资源「{}」：{err}", dest.display()))?;
    }
    if fs::hard_link(source, dest).is_err() {
        fs::copy(source, dest)
            .map_err(|err| format!("复制资源失败「{}」：{err}", dest.display()))?;
    }
    Ok(())
}

fn account_file(hub: &ProgressHub, outcome: FileFetchOutcome) {
    if let FileFetchOutcome::AlreadyPresent { bytes } = outcome {
        hub.add_delta(bytes as i64);
    }
    hub.add_completed(1);
}

fn finish_download(
    hub: &ProgressHub,
    provider: DownloadProviderKind,
    result: Result<InstalledClient, String>,
) -> Result<InstalledClient, String> {
    match result {
        Ok(installed) => {
            hub.complete(format!(
                "已用{}安装 {}，共 {} 个文件",
                provider.label(),
                installed.id,
                installed.file_count
            ));
            Ok(installed)
        }
        Err(err) => {
            let stage = if is_cancel_error(&err) {
                ClientDownloadStage::Cancelled
            } else {
                ClientDownloadStage::Failed
            };
            hub.fail(stage, err.clone());
            Err(err)
        }
    }
}

fn optional_sha1(value: &str) -> Result<Option<String>, String> {
    if value.trim().is_empty() {
        Ok(None)
    } else {
        plan::normalize_sha1(value).map(Some)
    }
}

async fn read_metadata_file(path: &Path) -> Result<Vec<u8>, String> {
    let bytes = tokio::fs::read(path)
        .await
        .map_err(|err| format!("无法读取「{}」：{err}", path.display()))?;
    if bytes.len() > MAX_METADATA_BYTES {
        return Err(format!("元数据文件过大：{}", path.display()));
    }
    Ok(bytes)
}

fn record_error(slot: &Mutex<Option<String>>, message: &str) {
    let mut guard = lock(slot);
    if guard.is_none() && !is_cancel_error(message) {
        *guard = Some(message.to_string());
    }
}

fn load_config(path: &Path) -> ClientDownloadConfig {
    let Ok(raw) = fs::read_to_string(path) else {
        return ClientDownloadConfig::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn save_config(path: &Path, config: &ClientDownloadConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|err| format!("无法创建配置目录：{err}"))?;
    }
    let raw =
        serde_json::to_string_pretty(config).map_err(|err| format!("无法保存下载源配置：{err}"))?;
    let temporary = path.with_extension("json.tmp");
    fs::write(&temporary, &raw).map_err(|err| format!("无法保存下载源配置：{err}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    if fs::rename(&temporary, path).is_err() {
        fs::write(path, raw).map_err(|err| format!("无法保存下载源配置：{err}"))?;
        let _ = fs::remove_file(&temporary);
    }
    Ok(())
}

fn default_task_id(version_id: &str) -> String {
    format!("client-{version_id}-{}", unix_millis())
}

fn unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

fn unix_millis() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0)
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|err| err.into_inner())
}

impl ProgressHub {
    fn new(task_id: String, version_id: String, callback: Option<ClientProgressCallback>) -> Self {
        Self {
            inner: Arc::new(ProgressInner {
                task_id,
                version_id,
                callback,
                state: Mutex::new(ProgressState {
                    stage: ClientDownloadStage::Preparing,
                    current_file: String::new(),
                    message: "正在准备下载...".to_string(),
                    completed_files: 0,
                    total_files: 0,
                    downloaded_bytes: 0,
                    total_bytes: 0,
                }),
                last_emit: Mutex::new(None),
            }),
        }
    }

    fn set_status(&self, stage: ClientDownloadStage, current: &str, message: &str, force: bool) {
        {
            let mut state = lock(&self.inner.state);
            state.stage = stage;
            state.current_file = current.to_string();
            state.message = message.to_string();
        }
        self.poke(force);
    }

    fn set_totals(&self, total_files: u32, total_bytes: u64) {
        let mut state = lock(&self.inner.state);
        state.total_files = total_files;
        state.total_bytes = total_bytes;
    }

    fn add_delta(&self, delta: i64) {
        {
            let mut state = lock(&self.inner.state);
            if delta >= 0 {
                state.downloaded_bytes = state.downloaded_bytes.saturating_add(delta as u64);
            } else {
                state.downloaded_bytes =
                    state.downloaded_bytes.saturating_sub(delta.unsigned_abs());
            }
        }
        self.poke(false);
    }

    fn add_completed(&self, count: u32) {
        {
            let mut state = lock(&self.inner.state);
            state.completed_files = state.completed_files.saturating_add(count);
        }
        self.poke(false);
    }

    fn downloaded_bytes(&self) -> u64 {
        lock(&self.inner.state).downloaded_bytes
    }

    fn completed_files(&self) -> u32 {
        lock(&self.inner.state).completed_files
    }

    fn total_files(&self) -> u32 {
        lock(&self.inner.state).total_files
    }

    fn total_bytes(&self) -> u64 {
        lock(&self.inner.state).total_bytes
    }

    fn complete(&self, message: String) {
        {
            let mut state = lock(&self.inner.state);
            state.stage = ClientDownloadStage::Completed;
            state.current_file.clear();
            state.message = message;
            state.completed_files = state.total_files.max(state.completed_files);
            if state.total_bytes > 0 {
                state.downloaded_bytes = state.downloaded_bytes.max(state.total_bytes);
            }
        }
        self.poke(true);
    }

    fn fail(&self, stage: ClientDownloadStage, message: String) {
        {
            let mut state = lock(&self.inner.state);
            state.stage = stage;
            state.message = message;
        }
        self.poke(true);
    }

    fn poke(&self, force: bool) {
        let Some(callback) = &self.inner.callback else {
            return;
        };
        {
            let mut last = lock(&self.inner.last_emit);
            let now = Instant::now();
            if !force {
                if let Some(previous) = *last {
                    if now.duration_since(previous) < PROGRESS_EVENT_INTERVAL {
                        return;
                    }
                }
            }
            *last = Some(now);
        }
        callback(self.snapshot());
    }

    fn snapshot(&self) -> ClientDownloadProgress {
        let state = lock(&self.inner.state);
        let percent = if state.stage == ClientDownloadStage::Completed {
            100.0
        } else if state.total_bytes > 0 {
            ((state.downloaded_bytes as f64 / state.total_bytes as f64) * 100.0).clamp(0.0, 100.0)
                as f32
        } else if state.total_files > 0 {
            ((state.completed_files as f64 / state.total_files as f64) * 100.0).clamp(0.0, 100.0)
                as f32
        } else {
            0.0
        };
        ClientDownloadProgress {
            task_id: self.inner.task_id.clone(),
            version_id: self.inner.version_id.clone(),
            stage: state.stage,
            current_file: state.current_file.clone(),
            completed_files: state.completed_files,
            total_files: state.total_files,
            downloaded_bytes: state.downloaded_bytes,
            total_bytes: state.total_bytes,
            percent,
            message: state.message.clone(),
        }
    }
}
