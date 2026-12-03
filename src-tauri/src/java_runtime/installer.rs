//! 安全的 Java 运行时下载、校验和验证、防路径穿越解压与安装后探测模块。
//!
//! 安全保障：
//! 1. 强制 HTTPS 下载（生产环境拒绝明文 HTTP）；
//! 2. 流式下载支持实时进度、用户取消与失败重试；
//! 3. 下载完成后强制校验官方校验和（SHA-256 或 SHA-1）；校验失败立即删除临时文件并返回错误以触发来源回退；
//! 4. 解压 `.zip` 时严格检测路径穿越（Zip Slip、`..`、绝对路径、越界符号链接），绝不执行任何外部安装脚本；
//! 5. 安装后执行 `java -XshowSettings:properties -version` 校验可执行性、主版本号与 64 位架构匹配，失败则清理暂存目录。

use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use sha1::Digest as _;
use sha2::Digest as _;

use crate::java_runtime::config::{MANAGED_MARKER_FILE, ManagedRuntimeMarker, MirrorConfig};
use crate::java_runtime::messages;
use crate::java_runtime::mirror::{resolve_candidate_urls, validate_download_url};
use crate::java_runtime::probe::{find_java_exe_in_dir, probe_java_executable};
use crate::java_runtime::provider::mojang::{
    MojangManifestFileEntry, fetch_and_verify_mojang_manifest,
};
use crate::java_runtime::types::{
    ChecksumAlgorithm, ChecksumSpec, DownloadProgressEvent, InstallStage, JavaBuildPackage,
    JavaRuntimeEntry, JavaRuntimeError, PackageFormat, RuntimeOrigin, VerificationStatus,
};

const MAX_RETRIES_PER_URL: usize = 2;

/// 轻量级可克隆取消令牌。
#[derive(Debug, Clone, Default)]
pub struct CancelToken {
    cancelled: Arc<AtomicBool>,
}

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }
}

pub type ProgressCallback = Arc<dyn Fn(DownloadProgressEvent) + Send + Sync>;

/// 安装后运行时验证接口（默认使用真实 `java -XshowSettings:properties -version` 探测；测试可注入替身）。
pub trait RuntimeVerifier: Send + Sync {
    fn verify_installed(
        &self,
        java_exe: &Path,
        marker: ManagedRuntimeMarker,
        source_detail: String,
    ) -> JavaRuntimeEntry;
}

pub struct SystemJavaVerifier;

impl RuntimeVerifier for SystemJavaVerifier {
    fn verify_installed(
        &self,
        java_exe: &Path,
        marker: ManagedRuntimeMarker,
        source_detail: String,
    ) -> JavaRuntimeEntry {
        probe_java_executable(
            java_exe,
            RuntimeOrigin::Managed,
            source_detail,
            Some(marker),
        )
    }
}

/// 保证无论正常退出还是中途错误/取消，暂存目录都会被自动清理。
struct StagingDirGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingDirGuard {
    fn new(path: PathBuf) -> Result<Self, std::io::Error> {
        fs::create_dir_all(&path)?;
        Ok(Self { path, armed: true })
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.armed && self.path.exists() {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}

/// 下载、校验、解压并验证一个 Java 构建，最终原子落盘到 `<managed_dir>/<runtime_id>`。
#[allow(clippy::too_many_arguments)]
pub async fn install_build_package(
    client: &reqwest::Client,
    build: &JavaBuildPackage,
    managed_dir: &Path,
    mirrors: &MirrorConfig,
    task_id: &str,
    cancel: &CancelToken,
    progress_cb: Option<&ProgressCallback>,
    verifier: &dyn RuntimeVerifier,
    allow_local_http: bool,
) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
    fs::create_dir_all(managed_dir).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Extracting,
            format!("无法创建托管目录「{}」：{e}", managed_dir.display()),
        )
    })?;

    let staging_root = managed_dir.join(".staging").join(task_id);
    let mut staging_guard = StagingDirGuard::new(staging_root.clone()).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Downloading,
            format!("无法创建临时暂存目录：{e}"),
        )
    })?;

    let extract_dir = staging_root.join("runtime");
    fs::create_dir_all(&extract_dir).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Extracting,
            format!("无法创建临时解压目录：{e}"),
        )
    })?;

    match build.format {
        PackageFormat::ZipArchive => {
            install_zip_archive(
                client,
                build,
                &staging_root,
                &extract_dir,
                mirrors,
                task_id,
                cancel,
                progress_cb,
                allow_local_http,
            )
            .await?;
        }
        PackageFormat::MojangManifest => {
            install_mojang_manifest(
                client,
                build,
                &extract_dir,
                mirrors,
                task_id,
                cancel,
                progress_cb,
                allow_local_http,
            )
            .await?;
        }
    }

    if cancel.is_cancelled() {
        emit_progress(
            progress_cb,
            task_id,
            build,
            InstallStage::Cancelled,
            0,
            Some(build.file_size),
            0.0,
            "安装已取消，已清理临时文件".to_string(),
        );
        return Err(JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Cancelled,
            messages::err_cancelled(&build.provider_name, InstallStage::PostInstallProbe),
        )
        .mark_cancelled());
    }

    // 安装后定位 java.exe 并验证版本、可执行性与架构匹配
    emit_progress(
        progress_cb,
        task_id,
        build,
        InstallStage::PostInstallProbe,
        build.file_size,
        Some(build.file_size),
        95.0,
        "正在执行 java -version 验证运行时版本与架构...".to_string(),
    );

    let bin_name = if cfg!(windows) { "java.exe" } else { "java" };
    let java_exe = find_java_exe_in_dir(&extract_dir, bin_name, 3).ok_or_else(|| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::PostInstallProbe,
            format!(
                "来源「{}」解压后未找到 {bin_name} 可执行文件，已清理异常文件。",
                build.provider_name
            ),
        )
    })?;

    let java_rel = java_exe
        .strip_prefix(&extract_dir)
        .unwrap_or(&java_exe)
        .to_string_lossy()
        .to_string();

    let runtime_id = build_runtime_id(build);
    let now_secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let marker = ManagedRuntimeMarker {
        id: runtime_id.clone(),
        provider_id: build.provider_id.clone(),
        provider_name: build.provider_name.clone(),
        major_version: build.major_version,
        full_version: build.full_version.clone(),
        release_name: build.release_name.clone(),
        arch: build.platform.arch.as_str().to_string(),
        java_relative_path: java_rel.clone(),
        checksum_algorithm: build.checksum.algorithm.as_str().to_string(),
        checksum_value: build.checksum.value.clone(),
        installed_at: now_secs,
    };

    let source_detail = format!("启动器托管 ({})", build.provider_name);
    let probed = verifier.verify_installed(&java_exe, marker.clone(), source_detail.clone());

    let arch_ok =
        probed.arch == build.platform.arch && (!build.platform.arch.is_64bit() || probed.is_64bit);
    let major_ok = probed.major_version == Some(build.major_version);
    if probed.verification_status != VerificationStatus::Verified || !major_ok || !arch_ok {
        return Err(JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::PostInstallProbe,
            messages::err_post_verify_mismatch(
                &build.provider_name,
                build.major_version,
                probed.major_version,
                build.platform.arch.as_str(),
                probed.arch.as_str(),
            ),
        ));
    }

    // 写入托管标记文件并原子迁移至最终托管目录
    emit_progress(
        progress_cb,
        task_id,
        build,
        InstallStage::Finalizing,
        build.file_size,
        Some(build.file_size),
        98.0,
        "正在写入托管标记并完成部署...".to_string(),
    );

    let marker_json = serde_json::to_string_pretty(&marker).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Finalizing,
            format!("序列化托管标记失败：{e}"),
        )
    })?;
    fs::write(extract_dir.join(MANAGED_MARKER_FILE), marker_json).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Finalizing,
            format!("写入托管标记文件失败：{e}"),
        )
    })?;

    let final_dir = managed_dir.join(&runtime_id);
    if final_dir.exists() {
        fs::remove_dir_all(&final_dir).map_err(|e| {
            JavaRuntimeError::with_context(
                &build.provider_id,
                InstallStage::Finalizing,
                format!("清理旧版本托管目录失败：{e}"),
            )
        })?;
    }

    fs::rename(&extract_dir, &final_dir).map_err(|e| {
        JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Finalizing,
            format!("移动运行时目录到托管位置失败：{e}"),
        )
    })?;

    // 清理残余暂存外层目录（如临时 zip）
    staging_guard.disarm();
    let _ = fs::remove_dir_all(&staging_root);

    let final_java_exe = final_dir.join(&java_rel);
    let final_entry = verifier.verify_installed(&final_java_exe, marker, source_detail);

    emit_progress(
        progress_cb,
        task_id,
        build,
        InstallStage::Completed,
        build.file_size,
        Some(build.file_size),
        100.0,
        format!(
            "Java {}（{}）安装并校验完成",
            build.major_version, build.provider_name
        ),
    );

    Ok(final_entry)
}

#[allow(clippy::too_many_arguments)]
async fn install_zip_archive(
    client: &reqwest::Client,
    build: &JavaBuildPackage,
    staging_root: &Path,
    extract_dir: &Path,
    mirrors: &MirrorConfig,
    task_id: &str,
    cancel: &CancelToken,
    progress_cb: Option<&ProgressCallback>,
    allow_local_http: bool,
) -> Result<(), JavaRuntimeError> {
    let archive_path = staging_root.join("runtime.zip");

    download_file_with_mirrors_and_retries(
        client,
        &build.download_url,
        &archive_path,
        build,
        mirrors,
        task_id,
        cancel,
        progress_cb,
        allow_local_http,
    )
    .await?;

    // 校验和检查（失败立即删除临时归档）
    emit_progress(
        progress_cb,
        task_id,
        build,
        InstallStage::VerifyingChecksum,
        build.file_size,
        Some(build.file_size),
        80.0,
        format!(
            "正在进行 {} 校验和校验...",
            build.checksum.algorithm.as_str()
        ),
    );

    if let Err(err) = verify_file_checksum(&archive_path, &build.checksum, &build.provider_id) {
        let _ = fs::remove_file(&archive_path);
        return Err(err);
    }

    if cancel.is_cancelled() {
        let _ = fs::remove_file(&archive_path);
        return Err(JavaRuntimeError::with_context(
            &build.provider_id,
            InstallStage::Cancelled,
            messages::err_cancelled(&build.provider_name, InstallStage::Extracting),
        )
        .mark_cancelled());
    }

    emit_progress(
        progress_cb,
        task_id,
        build,
        InstallStage::Extracting,
        build.file_size,
        Some(build.file_size),
        88.0,
        "校验通过，正在安全解压官方归档...".to_string(),
    );

    extract_zip_safely(&archive_path, extract_dir, &build.provider_id)?;
    let _ = fs::remove_file(&archive_path);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn install_mojang_manifest(
    client: &reqwest::Client,
    build: &JavaBuildPackage,
    extract_dir: &Path,
    mirrors: &MirrorConfig,
    task_id: &str,
    cancel: &CancelToken,
    progress_cb: Option<&ProgressCallback>,
    allow_local_http: bool,
) -> Result<(), JavaRuntimeError> {
    let manifest = fetch_and_verify_mojang_manifest(
        client,
        &build.download_url,
        &build.checksum.value,
        &build.provider_id,
        mirrors,
        allow_local_http,
    )
    .await?;

    let mut total_bytes: u64 = 0;
    let mut file_tasks = Vec::new();
    let mut dir_tasks = Vec::new();

    for (rel_path, entry) in manifest.files {
        let safe_rel = validate_relative_path(&rel_path, &build.provider_id)?;
        match entry {
            MojangManifestFileEntry::Directory {} => {
                dir_tasks.push(safe_rel);
            }
            MojangManifestFileEntry::File {
                executable,
                downloads,
            } => {
                let artifact = downloads.raw.ok_or_else(|| {
                    JavaRuntimeError::with_context(
                        &build.provider_id,
                        InstallStage::QueryMetadata,
                        format!("Mojang 清单文件「{rel_path}」缺少 raw 下载项"),
                    )
                })?;
                total_bytes = total_bytes.saturating_add(artifact.size);
                file_tasks.push((safe_rel, executable, artifact));
            }
            MojangManifestFileEntry::Link { .. } => {
                // Windows 运行时一般不含符号链接；忽略不安全越界链接
            }
        }
    }

    for dir_rel in dir_tasks {
        fs::create_dir_all(extract_dir.join(dir_rel)).map_err(|e| {
            JavaRuntimeError::with_context(
                &build.provider_id,
                InstallStage::Extracting,
                format!("创建运行时目录失败：{e}"),
            )
        })?;
    }

    let mut downloaded_so_far: u64 = 0;
    for (rel_path, executable, artifact) in file_tasks {
        if cancel.is_cancelled() {
            return Err(JavaRuntimeError::with_context(
                &build.provider_id,
                InstallStage::Cancelled,
                messages::err_cancelled(&build.provider_name, InstallStage::Downloading),
            )
            .mark_cancelled());
        }

        let dest = extract_dir.join(&rel_path);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(|e| {
                JavaRuntimeError::with_context(
                    &build.provider_id,
                    InstallStage::Extracting,
                    format!("创建父目录失败：{e}"),
                )
            })?;
        }

        let tmp_dest = dest.with_extension("tmcl.part");
        download_single_artifact(
            client,
            &artifact.url,
            &tmp_dest,
            &build.provider_id,
            &build.provider_name,
            mirrors,
            cancel,
            allow_local_http,
            None,
        )
        .await?;

        let file_checksum = ChecksumSpec {
            algorithm: ChecksumAlgorithm::Sha1,
            value: artifact.sha1.clone(),
        };
        if let Err(err) = verify_file_checksum(&tmp_dest, &file_checksum, &build.provider_id) {
            let _ = fs::remove_file(&tmp_dest);
            return Err(err);
        }

        fs::rename(&tmp_dest, &dest).map_err(|e| {
            JavaRuntimeError::with_context(
                &build.provider_id,
                InstallStage::Extracting,
                format!("写入运行时文件失败：{e}"),
            )
        })?;

        #[cfg(unix)]
        if executable {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&dest, fs::Permissions::from_mode(0o755));
        }
        #[cfg(not(unix))]
        let _ = executable;

        downloaded_so_far = downloaded_so_far.saturating_add(artifact.size);
        let pct = if total_bytes > 0 {
            ((downloaded_so_far as f64 / total_bytes as f64) * 90.0).min(90.0) as f32
        } else {
            50.0
        };
        emit_progress(
            progress_cb,
            task_id,
            build,
            InstallStage::Downloading,
            downloaded_so_far,
            Some(total_bytes),
            pct,
            format!(
                "正在下载并校验 Mojang 运行时文件（{}）...",
                rel_path.display()
            ),
        );
    }

    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_file_with_mirrors_and_retries(
    client: &reqwest::Client,
    official_url: &str,
    dest_path: &Path,
    build: &JavaBuildPackage,
    mirrors: &MirrorConfig,
    task_id: &str,
    cancel: &CancelToken,
    progress_cb: Option<&ProgressCallback>,
    allow_local_http: bool,
) -> Result<(), JavaRuntimeError> {
    let task_id_owned = task_id.to_string();
    let build_cloned = build.clone();
    let cb_cloned = progress_cb.cloned();

    let chunk_hook: Option<Box<dyn Fn(u64, Option<u64>) + Send + Sync>> =
        Some(Box::new(move |downloaded, total| {
            let eff_total = total.or(if build_cloned.file_size > 0 {
                Some(build_cloned.file_size)
            } else {
                None
            });
            let pct = match eff_total {
                Some(t) if t > 0 => ((downloaded as f64 / t as f64) * 78.0).min(78.0) as f32,
                _ => 0.0,
            };
            emit_progress(
                cb_cloned.as_ref(),
                &task_id_owned,
                &build_cloned,
                InstallStage::Downloading,
                downloaded,
                eff_total,
                pct,
                format!(
                    "正在从 {} 下载 Java {}...",
                    build_cloned.provider_name, build_cloned.major_version
                ),
            );
        }));

    download_single_artifact(
        client,
        official_url,
        dest_path,
        &build.provider_id,
        &build.provider_name,
        mirrors,
        cancel,
        allow_local_http,
        chunk_hook,
    )
    .await
}

#[allow(clippy::too_many_arguments)]
async fn download_single_artifact(
    client: &reqwest::Client,
    official_url: &str,
    dest_path: &Path,
    provider_id: &str,
    provider_name: &str,
    mirrors: &MirrorConfig,
    cancel: &CancelToken,
    allow_local_http: bool,
    on_progress: Option<Box<dyn Fn(u64, Option<u64>) + Send + Sync>>,
) -> Result<(), JavaRuntimeError> {
    let candidates = resolve_candidate_urls(official_url, provider_id, mirrors);
    let mut last_err: Option<JavaRuntimeError> = None;

    for candidate in candidates {
        let parsed = match validate_download_url(
            &candidate,
            provider_id,
            InstallStage::Downloading,
            allow_local_http,
        ) {
            Ok(u) => u,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };

        for attempt in 0..=MAX_RETRIES_PER_URL {
            if cancel.is_cancelled() {
                let _ = fs::remove_file(dest_path);
                return Err(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Cancelled,
                    messages::err_cancelled(provider_name, InstallStage::Downloading),
                )
                .mark_cancelled());
            }

            if attempt > 0 {
                let backoff = Duration::from_millis(300 * (1u64 << (attempt - 1)));
                tokio::time::sleep(backoff).await;
            }

            let mut resp = match client.get(parsed.as_str()).send().await {
                Ok(r) => r,
                Err(e) => {
                    last_err = Some(JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::Downloading,
                        messages::err_network(
                            provider_name,
                            InstallStage::Downloading,
                            &e.to_string(),
                        ),
                    ));
                    continue;
                }
            };

            let status = resp.status();
            if !status.is_success() {
                let err = JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Downloading,
                    messages::err_http_status(
                        provider_name,
                        InstallStage::Downloading,
                        status.as_u16(),
                        parsed.as_str(),
                    ),
                )
                .with_http_status(status.as_u16());
                last_err = Some(err);
                // 4xx（除 429/408）直接尝试下一个镜像/来源，不做无意义重试
                if status.is_client_error() && status.as_u16() != 429 && status.as_u16() != 408 {
                    break;
                }
                continue;
            }

            let content_len = resp.content_length();
            let mut file = match File::create(dest_path) {
                Ok(f) => f,
                Err(e) => {
                    return Err(JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::Downloading,
                        format!("无法创建临时下载文件：{e}"),
                    ));
                }
            };

            let mut downloaded: u64 = 0;
            let mut stream_ok = true;

            loop {
                if cancel.is_cancelled() {
                    drop(file);
                    let _ = fs::remove_file(dest_path);
                    return Err(JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::Cancelled,
                        messages::err_cancelled(provider_name, InstallStage::Downloading),
                    )
                    .mark_cancelled());
                }

                match resp.chunk().await {
                    Ok(Some(chunk)) => {
                        if let Err(e) = file.write_all(&chunk) {
                            drop(file);
                            let _ = fs::remove_file(dest_path);
                            return Err(JavaRuntimeError::with_context(
                                provider_id,
                                InstallStage::Downloading,
                                format!("写入下载文件失败：{e}"),
                            ));
                        }
                        downloaded = downloaded.saturating_add(chunk.len() as u64);
                        if let Some(ref hook) = on_progress {
                            hook(downloaded, content_len);
                        }
                    }
                    Ok(None) => break,
                    Err(e) => {
                        stream_ok = false;
                        last_err = Some(JavaRuntimeError::with_context(
                            provider_id,
                            InstallStage::Downloading,
                            messages::err_network(
                                provider_name,
                                InstallStage::Downloading,
                                &e.to_string(),
                            ),
                        ));
                        break;
                    }
                }
            }

            if stream_ok {
                let _ = file.flush();
                return Ok(());
            } else {
                drop(file);
                let _ = fs::remove_file(dest_path);
            }
        }
    }

    Err(last_err.unwrap_or_else(|| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Downloading,
            messages::err_network(
                provider_name,
                InstallStage::Downloading,
                "所有下载地址均失败",
            ),
        )
    }))
}

/// 校验文件的 SHA-256 或 SHA-1 摘要。
pub fn verify_file_checksum(
    file_path: &Path,
    expected: &ChecksumSpec,
    provider_id: &str,
) -> Result<(), JavaRuntimeError> {
    let mut file = File::open(file_path).map_err(|e| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::VerifyingChecksum,
            format!("无法读取待校验文件：{e}"),
        )
    })?;

    let mut buf = [0u8; 64 * 1024];
    let actual = match expected.algorithm {
        ChecksumAlgorithm::Sha256 => {
            let mut hasher = sha2::Sha256::new();
            loop {
                let n = file.read(&mut buf).map_err(|e| {
                    JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::VerifyingChecksum,
                        format!("读取文件计算 SHA-256 失败：{e}"),
                    )
                })?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
        ChecksumAlgorithm::Sha1 => {
            let mut hasher = sha1::Sha1::new();
            loop {
                let n = file.read(&mut buf).map_err(|e| {
                    JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::VerifyingChecksum,
                        format!("读取文件计算 SHA-1 失败：{e}"),
                    )
                })?;
                if n == 0 {
                    break;
                }
                hasher.update(&buf[..n]);
            }
            hex::encode(hasher.finalize())
        }
    };

    let expected_norm = expected.value.trim().to_ascii_lowercase();
    if expected_norm.is_empty() || !actual.eq_ignore_ascii_case(&expected_norm) {
        return Err(JavaRuntimeError::with_context(
            provider_id,
            InstallStage::VerifyingChecksum,
            messages::err_checksum_mismatch(
                provider_id,
                expected.algorithm.as_str(),
                &expected_norm,
                &actual,
            ),
        )
        .mark_checksum_failed());
    }

    Ok(())
}

/// 安全解压 `.zip` 归档：
/// - 拦截所有路径穿越条目（`..`、根路径、Windows 盘符前缀）；
/// - 拒绝符号链接以防目录逃逸；
/// - 自动剥离单一顶层包裹目录（如 `jdk-21.0.5+11-jre/`）。
pub fn extract_zip_safely(
    archive_path: &Path,
    dest_dir: &Path,
    provider_id: &str,
) -> Result<(), JavaRuntimeError> {
    let file = File::open(archive_path).map_err(|e| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Extracting,
            format!("无法打开压缩包文件：{e}"),
        )
    })?;

    let mut archive = zip::ZipArchive::new(file).map_err(|e| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Extracting,
            format!("无法解析 ZIP 压缩包：{e}"),
        )
    })?;

    // 第一遍扫描：全量校验所有条目路径，确保无路径穿越，并判断是否共享唯一顶层目录
    let mut common_top: Option<String> = None;
    let mut can_strip_top = true;

    for idx in 0..archive.len() {
        let entry = archive.by_index(idx).map_err(|e| {
            JavaRuntimeError::with_context(
                provider_id,
                InstallStage::Extracting,
                format!("读取压缩包条目失败：{e}"),
            )
        })?;
        let raw_name = entry.name().to_string();
        let safe_rel = validate_relative_path(&raw_name, provider_id)?;
        if entry.enclosed_name().is_none() {
            return Err(JavaRuntimeError::with_context(
                provider_id,
                InstallStage::Extracting,
                messages::err_zip_slip(&raw_name),
            ));
        }

        let mut comps = safe_rel.components();
        if let Some(Component::Normal(first)) = comps.next() {
            let first_str = first.to_string_lossy().to_string();
            match &common_top {
                None => common_top = Some(first_str),
                Some(prev) if prev != &first_str => can_strip_top = false,
                _ => {}
            }
            // 如果顶层直接是文件而非目录，不能剥离
            if !entry.is_dir() && comps.next().is_none() {
                can_strip_top = false;
            }
        } else {
            can_strip_top = false;
        }
    }

    let strip_prefix = if can_strip_top { common_top } else { None };
    let dest_canon = fs::canonicalize(dest_dir).unwrap_or_else(|_| dest_dir.to_path_buf());

    // 第二遍解压写入
    for idx in 0..archive.len() {
        let mut entry = archive.by_index(idx).map_err(|e| {
            JavaRuntimeError::with_context(
                provider_id,
                InstallStage::Extracting,
                format!("读取压缩包条目失败：{e}"),
            )
        })?;

        if entry.is_symlink() {
            // 安全起见跳过归档内符号链接，防止目录逃逸
            continue;
        }

        let raw_name = entry.name().to_string();
        let safe_rel = validate_relative_path(&raw_name, provider_id)?;
        let rel_after_strip = if let Some(ref prefix) = strip_prefix {
            match safe_rel.strip_prefix(prefix) {
                Ok(stripped) if !stripped.as_os_str().is_empty() => stripped.to_path_buf(),
                Ok(_) => continue,
                Err(_) => safe_rel,
            }
        } else {
            safe_rel
        };

        let out_path = dest_canon.join(&rel_after_strip);
        if !out_path.starts_with(&dest_canon) {
            return Err(JavaRuntimeError::with_context(
                provider_id,
                InstallStage::Extracting,
                messages::err_zip_slip(&raw_name),
            ));
        }

        if entry.is_dir() {
            fs::create_dir_all(&out_path).map_err(|e| {
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Extracting,
                    format!("创建解压目录失败：{e}"),
                )
            })?;
        } else {
            if let Some(parent) = out_path.parent() {
                fs::create_dir_all(parent).map_err(|e| {
                    JavaRuntimeError::with_context(
                        provider_id,
                        InstallStage::Extracting,
                        format!("创建解压父目录失败：{e}"),
                    )
                })?;
            }
            let mut out_file = File::create(&out_path).map_err(|e| {
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Extracting,
                    format!("创建解压目标文件失败：{e}"),
                )
            })?;
            std::io::copy(&mut entry, &mut out_file).map_err(|e| {
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Extracting,
                    format!("解压文件内容失败：{e}"),
                )
            })?;
        }
    }

    Ok(())
}

/// 严格校验归档或清单内的相对路径，禁止 `..`、绝对路径或 Windows 盘符前缀。
pub fn validate_relative_path(raw: &str, provider_id: &str) -> Result<PathBuf, JavaRuntimeError> {
    if raw.contains('\0') {
        return Err(JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Extracting,
            messages::err_zip_slip(raw),
        ));
    }

    // 统一将反斜杠转为正斜杠检查，防止跨平台路径穿越伪装
    let normalized = raw.replace('\\', "/");
    if normalized.starts_with('/') || normalized.contains(':') {
        return Err(JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Extracting,
            messages::err_zip_slip(raw),
        ));
    }

    let mut clean = PathBuf::new();
    for comp in Path::new(&normalized).components() {
        match comp {
            Component::Normal(part) => clean.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::Extracting,
                    messages::err_zip_slip(raw),
                ));
            }
        }
    }

    if clean.as_os_str().is_empty() {
        return Err(JavaRuntimeError::with_context(
            provider_id,
            InstallStage::Extracting,
            messages::err_zip_slip(raw),
        ));
    }

    Ok(clean)
}

pub fn build_runtime_id(build: &JavaBuildPackage) -> String {
    let ver_slug: String = build
        .full_version
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!(
        "java{}-{}-{}-{}",
        build.major_version,
        build.provider_id,
        build.platform.arch.as_str(),
        ver_slug
    )
}

#[allow(clippy::too_many_arguments)]
fn emit_progress(
    cb: Option<&ProgressCallback>,
    task_id: &str,
    build: &JavaBuildPackage,
    stage: InstallStage,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    percent: f32,
    message: String,
) {
    if let Some(callback) = cb {
        callback(DownloadProgressEvent {
            task_id: task_id.to_string(),
            major_version: build.major_version,
            provider_id: build.provider_id.clone(),
            provider_name: build.provider_name.clone(),
            stage,
            downloaded_bytes,
            total_bytes,
            percent,
            message,
        });
    }
}
