//! 带校验、重试、取消和体积上限的文件下载。

use std::path::{Path, PathBuf};
use std::time::Duration;

use sha1::Digest as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use url::Url;

use crate::client_download::plan::{normalize_sha1, MAX_FILE_BYTES};

pub(crate) const CANCEL_ERROR: &str = "已取消下载";
const ATTEMPTS_PER_URL: u32 = 2;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Debug, Clone)]
pub(crate) struct CancelToken {
    tx: std::sync::Arc<tokio::sync::watch::Sender<bool>>,
    rx: tokio::sync::watch::Receiver<bool>,
}

impl CancelToken {
    pub(crate) fn new() -> Self {
        let (tx, rx) = tokio::sync::watch::channel(false);
        Self {
            tx: std::sync::Arc::new(tx),
            rx,
        }
    }

    pub(crate) fn cancel(&self) {
        let _ = self.tx.send(true);
    }

    pub(crate) fn is_cancelled(&self) -> bool {
        *self.tx.borrow()
    }

    pub(crate) async fn cancelled(&self) {
        let mut rx = self.rx.clone();
        if *rx.borrow() {
            return;
        }
        while rx.changed().await.is_ok() {
            if *rx.borrow() {
                return;
            }
        }
    }
}

pub(crate) fn is_cancel_error(err: &str) -> bool {
    err.starts_with(CANCEL_ERROR)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FileFetchOutcome {
    Downloaded { bytes: u64 },
    AlreadyPresent { bytes: u64 },
}

pub(crate) async fn ensure_file<F>(
    client: &reqwest::Client,
    urls: &[String],
    dest: &Path,
    expected_sha1: Option<&str>,
    cancel: &CancelToken,
    allow_local_http: bool,
    on_delta: F,
) -> Result<FileFetchOutcome, String>
where
    F: Fn(i64),
{
    if cancel.is_cancelled() {
        return Err(CANCEL_ERROR.to_string());
    }
    let expected = match expected_sha1 {
        Some(value) => Some(normalize_sha1(value)?),
        None => None,
    };
    if let Some(sha1) = expected.as_deref() {
        if let Some(bytes) = matching_existing(dest, sha1).await? {
            return Ok(FileFetchOutcome::AlreadyPresent { bytes });
        }
    }
    if urls.is_empty() {
        return Err("没有可用的下载地址".to_string());
    }

    let mut errors = Vec::new();
    for url in urls {
        for attempt in 1..=ATTEMPTS_PER_URL {
            if cancel.is_cancelled() {
                return Err(CANCEL_ERROR.to_string());
            }
            match download_once(
                client,
                url,
                dest,
                expected.as_deref(),
                cancel,
                allow_local_http,
                &on_delta,
            )
            .await
            {
                Ok(bytes) => return Ok(FileFetchOutcome::Downloaded { bytes }),
                Err(err) if is_cancel_error(&err) => return Err(err),
                Err(err) => {
                    errors.push(format!("{url}：{err}"));
                    if attempt < ATTEMPTS_PER_URL {
                        tokio::select! {
                            _ = cancel.cancelled() => return Err(CANCEL_ERROR.to_string()),
                            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
                        }
                    }
                }
            }
        }
    }
    Err(format!("全部下载地址都失败：{}", errors.join("；")))
}

pub(crate) async fn read_first_ok(
    client: &reqwest::Client,
    urls: &[String],
    limit: usize,
    cancel: &CancelToken,
    allow_local_http: bool,
) -> Result<Vec<u8>, String> {
    if urls.is_empty() {
        return Err("没有可用的下载地址".to_string());
    }
    let mut errors = Vec::new();
    for url in urls {
        for attempt in 1..=ATTEMPTS_PER_URL {
            if cancel.is_cancelled() {
                return Err(CANCEL_ERROR.to_string());
            }
            match read_once(client, url, limit, cancel, allow_local_http).await {
                Ok(bytes) => return Ok(bytes),
                Err(err) if is_cancel_error(&err) => return Err(err),
                Err(err) => {
                    errors.push(format!("{url}：{err}"));
                    if attempt < ATTEMPTS_PER_URL {
                        tokio::select! {
                            _ = cancel.cancelled() => return Err(CANCEL_ERROR.to_string()),
                            _ = tokio::time::sleep(Duration::from_millis(300)) => {}
                        }
                    }
                }
            }
        }
    }
    Err(format!("全部下载地址都失败：{}", errors.join("；")))
}

pub(crate) fn validate_download_url(url: &str, allow_local_http: bool) -> Result<Url, String> {
    let parsed = Url::parse(url).map_err(|err| format!("无效的下载地址「{url}」：{err}"))?;
    match parsed.scheme() {
        "https" => Ok(parsed),
        "http" if allow_local_http && is_loopback(parsed.host_str()) => Ok(parsed),
        "http" => Err(format!("仅允许 HTTPS 下载，已拒绝：{url}")),
        _ => Err(format!("不支持的下载协议：{url}")),
    }
}

fn is_loopback(host: Option<&str>) -> bool {
    matches!(host, Some("127.0.0.1" | "localhost" | "[::1]"))
}

async fn matching_existing(dest: &Path, sha1: &str) -> Result<Option<u64>, String> {
    if !dest.is_file() {
        return Ok(None);
    }
    let actual = hash_file(dest).await?;
    if actual.eq_ignore_ascii_case(sha1) {
        let len = tokio::fs::metadata(dest)
            .await
            .map_err(|err| format!("无法读取「{}」：{err}", dest.display()))?
            .len();
        Ok(Some(len))
    } else {
        Ok(None)
    }
}

pub(crate) async fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = tokio::fs::File::open(path)
        .await
        .map_err(|err| format!("无法读取「{}」：{err}", path.display()))?;
    let mut hasher = sha1::Sha1::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buf)
            .await
            .map_err(|err| format!("无法读取「{}」：{err}", path.display()))?;
        if read == 0 {
            break;
        }
        hasher.update(&buf[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

async fn download_once<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    expected_sha1: Option<&str>,
    cancel: &CancelToken,
    allow_local_http: bool,
    on_delta: &F,
) -> Result<u64, String>
where
    F: Fn(i64),
{
    let partial = partial_path(dest);
    let write_result = write_partial(
        client,
        url,
        dest,
        &partial,
        expected_sha1,
        cancel,
        allow_local_http,
        on_delta,
    )
    .await;

    match write_result {
        Ok(written) => match replace_file(&partial, dest).await {
            Ok(()) => Ok(written),
            Err(err) => {
                let _ = tokio::fs::remove_file(&partial).await;
                on_delta(-(written as i64));
                Err(err)
            }
        },
        Err((message, credited)) => {
            if credited != 0 {
                on_delta(-credited);
            }
            let _ = tokio::fs::remove_file(&partial).await;
            Err(message)
        }
    }
}

async fn write_partial<F>(
    client: &reqwest::Client,
    url: &str,
    dest: &Path,
    partial: &Path,
    expected_sha1: Option<&str>,
    cancel: &CancelToken,
    allow_local_http: bool,
    on_delta: &F,
) -> Result<u64, (String, i64)>
where
    F: Fn(i64),
{
    let parsed = validate_download_url(url, allow_local_http).map_err(|err| (err, 0))?;
    let request = client.get(parsed).timeout(REQUEST_TIMEOUT).send();
    tokio::pin!(request);
    let response = tokio::select! {
        _ = cancel.cancelled() => return Err((CANCEL_ERROR.to_string(), 0)),
        result = &mut request => result.map_err(|err| (format!("网络错误：{err}"), 0))?,
    };
    let status = response.status();
    if status.as_u16() != 200 {
        return Err((format!("HTTP {}", status.as_u16()), 0));
    }

    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|err| (format!("无法创建目录「{}」：{err}", parent.display()), 0))?;
    }

    let mut file = tokio::fs::File::create(partial)
        .await
        .map_err(|err| (format!("无法写入临时文件：{err}"), 0))?;
    let mut response = response;
    let mut hasher = sha1::Sha1::new();
    let mut written: u64 = 0;
    let mut credited: i64 = 0;

    loop {
        let chunk = tokio::select! {
            _ = cancel.cancelled() => return Err((CANCEL_ERROR.to_string(), credited)),
            result = response.chunk() => result.map_err(|err| (format!("下载中断：{err}"), credited))?,
        };
        let Some(chunk) = chunk else {
            break;
        };
        let len = chunk.len() as u64;
        written = written.saturating_add(len);
        if written > MAX_FILE_BYTES {
            return Err(("文件超过 512MB 上限，已中止".to_string(), credited));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|err| (format!("写入失败：{err}"), credited))?;
        on_delta(len as i64);
        credited += len as i64;
    }
    file.flush()
        .await
        .map_err(|err| (format!("写入失败：{err}"), credited))?;
    drop(file);

    if written == 0 {
        return Err(("下载结果为空".to_string(), credited));
    }
    if let Some(expected) = expected_sha1 {
        let actual = hex::encode(hasher.finalize());
        if !actual.eq_ignore_ascii_case(expected) {
            return Err((
                format!("SHA-1 不一致，期望 {expected}，实际 {actual}"),
                credited,
            ));
        }
    }
    Ok(written)
}

async fn read_once(
    client: &reqwest::Client,
    url: &str,
    limit: usize,
    cancel: &CancelToken,
    allow_local_http: bool,
) -> Result<Vec<u8>, String> {
    let parsed = validate_download_url(url, allow_local_http)?;
    let request = client.get(parsed).timeout(REQUEST_TIMEOUT).send();
    tokio::pin!(request);
    let mut response = tokio::select! {
        _ = cancel.cancelled() => return Err(CANCEL_ERROR.to_string()),
        result = &mut request => result.map_err(|err| format!("网络错误：{err}"))?,
    };
    if response.status().as_u16() != 200 {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    let mut body = Vec::new();
    while let Some(chunk) = tokio::select! {
        _ = cancel.cancelled() => return Err(CANCEL_ERROR.to_string()),
        result = response.chunk() => result.map_err(|err| format!("下载中断：{err}"))?,
    } {
        if body.len().saturating_add(chunk.len()) > limit {
            return Err("响应体积超过上限".to_string());
        }
        body.extend_from_slice(&chunk);
    }
    if body.is_empty() {
        return Err("下载结果为空".to_string());
    }
    Ok(body)
}

async fn replace_file(partial: &Path, dest: &Path) -> Result<(), String> {
    let backup = backup_path(dest);
    let had_dest = dest.exists();
    if had_dest {
        let _ = tokio::fs::remove_file(&backup).await;
        tokio::fs::rename(dest, &backup)
            .await
            .map_err(|err| format!("无法替换已有文件「{}」：{err}", dest.display()))?;
    }
    if let Err(err) = tokio::fs::rename(partial, dest).await {
        if had_dest {
            let _ = tokio::fs::rename(&backup, dest).await;
        }
        return Err(format!("无法保存文件「{}」：{err}", dest.display()));
    }
    if had_dest {
        let _ = tokio::fs::remove_file(&backup).await;
    }
    Ok(())
}

fn partial_path(dest: &Path) -> PathBuf {
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    dest.with_file_name(format!("{name}.tmcl-part"))
}

fn backup_path(dest: &Path) -> PathBuf {
    let name = dest.file_name().unwrap_or_default().to_string_lossy();
    dest.with_file_name(format!("{name}.tmcl-bak"))
}
