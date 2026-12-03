//! Java 运行时总控管理器（`JavaRuntimeManager`）。
//!
//! 职责边界：
//! - 统一管理配置持久化、来源注册表、本机发现、托管安装/取消/卸载、手动路径校验、全局默认与实例覆写；
//! - 按配置优先级调用可插拔 `JavaProvider`，并在任一来源失败（网络/HTTP/校验和/安装后探测失败）时自动回退到下一个已启用来源；
//! - 为给定 Minecraft 版本与实例解析最佳可用 Java：优先复用本机/已托管的兼容 64 位运行时，缺失且开启自动下载时再触发下载；
//! - 严格执行卸载安全边界：仅允许卸载托管目录内带 `.tmcl-managed-runtime.json` 标记的运行时，严禁删除系统或手动指定的 Java。

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::java_runtime::config::{
    InstanceJavaOverride, InstanceJavaOverrideStore, JavaRuntimeConfig, JavaSelectionRef,
    MANAGED_MARKER_FILE, ManagedRuntimeMarker,
};
use crate::java_runtime::installer::{
    CancelToken, ProgressCallback, RuntimeVerifier, SystemJavaVerifier, install_build_package,
};
use crate::java_runtime::messages;
use crate::java_runtime::probe::{
    canonical_dedup_key, discover_all_runtimes, normalize_display_path, probe_java_executable,
    validate_manual_java_path,
};
use crate::java_runtime::provider::{ProviderQueryContext, ProviderRegistry};
use crate::java_runtime::types::{
    JavaBuildPackage, JavaResolveRequest, JavaRuntimeEntry, JavaRuntimeError, PlatformTarget,
    ProviderDescriptor, ResolutionSource, ResolvedJavaResult, RuntimeOrigin, VerificationStatus,
    VersionMatchResult,
};
use crate::java_runtime::version_match::match_minecraft_version;

pub struct JavaRuntimeManager {
    data_dir: PathBuf,
    config: Arc<RwLock<JavaRuntimeConfig>>,
    providers: Arc<ProviderRegistry>,
    http_client: reqwest::Client,
    active_tasks: Arc<Mutex<HashMap<String, CancelToken>>>,
    target_platform: PlatformTarget,
    verifier: Arc<dyn RuntimeVerifier>,
    allow_local_http_for_tests: bool,
    /// 测试可关闭系统环境变量/常见目录扫描，确保测试环境完全隔离。
    scan_system_locations: bool,
}

impl JavaRuntimeManager {
    pub fn new(data_dir: PathBuf, http_client: reqwest::Client) -> Self {
        let config = JavaRuntimeConfig::load_or_default(&data_dir);
        let _ = fs::create_dir_all(config.managed_dir_path());
        Self {
            data_dir,
            config: Arc::new(RwLock::new(config)),
            providers: Arc::new(ProviderRegistry::with_default_providers()),
            http_client,
            active_tasks: Arc::new(Mutex::new(HashMap::new())),
            target_platform: PlatformTarget::current(),
            verifier: Arc::new(SystemJavaVerifier),
            allow_local_http_for_tests: false,
            scan_system_locations: true,
        }
    }

    /// 供扩展或测试注入自定义 Provider 注册表、验证器与隔离参数。
    #[allow(clippy::too_many_arguments)]
    pub fn with_custom_components(
        data_dir: PathBuf,
        config: JavaRuntimeConfig,
        providers: ProviderRegistry,
        http_client: reqwest::Client,
        target_platform: PlatformTarget,
        verifier: Arc<dyn RuntimeVerifier>,
        allow_local_http_for_tests: bool,
        scan_system_locations: bool,
    ) -> Self {
        let _ = fs::create_dir_all(config.managed_dir_path());
        Self {
            data_dir,
            config: Arc::new(RwLock::new(config)),
            providers: Arc::new(providers),
            http_client,
            active_tasks: Arc::new(Mutex::new(HashMap::new())),
            target_platform,
            verifier,
            allow_local_http_for_tests,
            scan_system_locations,
        }
    }

    pub fn target_platform(&self) -> PlatformTarget {
        self.target_platform
    }

    pub fn get_config(&self) -> JavaRuntimeConfig {
        self.config.read().unwrap().clone()
    }

    pub fn update_config(
        &self,
        mut next: JavaRuntimeConfig,
    ) -> Result<JavaRuntimeConfig, JavaRuntimeError> {
        if next.managed_install_dir.trim().is_empty() {
            next.managed_install_dir = self.data_dir.join("runtimes").to_string_lossy().to_string();
        }
        fs::create_dir_all(next.managed_dir_path()).map_err(|e| {
            JavaRuntimeError::new(format!(
                "无法创建托管目录「{}」：{e}",
                next.managed_install_dir
            ))
        })?;
        next.save(&self.data_dir).map_err(JavaRuntimeError::new)?;
        *self.config.write().unwrap() = next.clone();
        Ok(next)
    }

    pub fn list_providers(&self) -> Vec<ProviderDescriptor> {
        self.providers.descriptors()
    }

    /// 查询单个 Provider 针对指定 Java 主版本的可下载构建列表。
    pub async fn query_provider_builds(
        &self,
        provider_id: &str,
        major_version: u32,
    ) -> Result<Vec<JavaBuildPackage>, JavaRuntimeError> {
        let provider = self.providers.get(provider_id).ok_or_else(|| {
            JavaRuntimeError::new(format!("未知的 Java 来源 ID：「{provider_id}」"))
        })?;
        let cfg = self.get_config();
        let custom_endpoint = cfg
            .providers
            .iter()
            .find(|p| p.id == provider_id)
            .and_then(|p| p.custom_endpoint.clone());
        let ctx = ProviderQueryContext {
            custom_endpoint,
            allow_local_http_for_tests: self.allow_local_http_for_tests,
        };
        provider
            .query_builds(
                major_version,
                self.target_platform,
                &self.http_client,
                &cfg.mirror,
                &ctx,
            )
            .await
    }

    /// 列出全部已发现、托管与手动指定的 Java 运行时（已去重，并标记全局默认项）。
    pub fn list_runtimes(&self) -> Vec<JavaRuntimeEntry> {
        let cfg = self.get_config();
        let mut entries = if self.scan_system_locations {
            discover_all_runtimes(&cfg.managed_dir_path(), &cfg.manual_paths)
        } else {
            self.discover_isolated_runtimes(&cfg)
        };

        for entry in &mut entries {
            entry.is_default = is_selection_match(cfg.global_default.as_ref(), entry);
        }

        entries
    }

    /// 隔离扫描模式（用于集成测试，仅扫描托管目录与手动路径，不扫宿主系统 PATH/Program Files）。
    fn discover_isolated_runtimes(&self, cfg: &JavaRuntimeConfig) -> Vec<JavaRuntimeEntry> {
        let mut out = Vec::new();
        let managed_dir = cfg.managed_dir_path();
        if let Ok(read_dir) = fs::read_dir(&managed_dir) {
            for entry in read_dir.flatten() {
                let dir = entry.path();
                if !dir.is_dir() {
                    continue;
                }
                let marker_path = dir.join(MANAGED_MARKER_FILE);
                let Ok(raw) = fs::read_to_string(&marker_path) else {
                    continue;
                };
                let Ok(marker) = serde_json::from_str::<ManagedRuntimeMarker>(&raw) else {
                    continue;
                };
                let java_exe = dir.join(&marker.java_relative_path);
                let source_detail = format!("启动器托管 ({})", marker.provider_name);
                out.push(
                    self.verifier
                        .verify_installed(&java_exe, marker, source_detail),
                );
            }
        }
        for raw in &cfg.manual_paths {
            let p = PathBuf::from(raw.trim());
            out.push(probe_java_executable(
                &p,
                RuntimeOrigin::Manual,
                "手动指定".to_string(),
                None,
            ));
        }
        out
    }

    /// 按运行时 ID 或路径重新探测并验证单个运行时。
    pub fn verify_runtime(&self, id_or_path: &str) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
        let list = self.list_runtimes();
        if let Some(found) = list
            .iter()
            .find(|r| r.id == id_or_path || paths_equal(&r.path, id_or_path))
        {
            return Ok(found.clone());
        }
        let path = Path::new(id_or_path);
        if path.exists() {
            return Ok(probe_java_executable(
                path,
                RuntimeOrigin::Manual,
                "按路径校验".to_string(),
                None,
            ));
        }
        Err(JavaRuntimeError::new(format!(
            "未找到指定的 Java 运行时：{id_or_path}"
        )))
    }

    /// 用户手动指定 `java.exe` 路径：严格验证存在性、可执行性、版本与架构匹配后保存。
    pub fn add_manual_runtime(&self, raw_path: &str) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
        let verified = validate_manual_java_path(raw_path, self.target_platform)?;

        let mut cfg = self.get_config();
        let new_key = canonical_dedup_key(Path::new(&verified.path));
        let exists = cfg
            .manual_paths
            .iter()
            .any(|p| canonical_dedup_key(Path::new(p)) == new_key);
        if !exists {
            cfg.manual_paths.push(verified.path.clone());
            self.update_config(cfg)?;
        }

        Ok(verified)
    }

    /// 仅从配置列表中移除手动路径记录，绝不删除磁盘上的任何文件。
    pub fn remove_manual_runtime(&self, raw_path: &str) -> Result<(), JavaRuntimeError> {
        let target_key = canonical_dedup_key(Path::new(raw_path));
        let mut cfg = self.get_config();
        let before = cfg.manual_paths.len();
        cfg.manual_paths
            .retain(|p| canonical_dedup_key(Path::new(p)) != target_key);
        if cfg.manual_paths.len() == before {
            return Err(JavaRuntimeError::new(format!(
                "手动路径列表中不存在：{raw_path}"
            )));
        }

        // 若全局默认指向该手动路径，一并复位为自动
        if let Some(JavaSelectionRef::ManualPath(ref def_p)) = cfg.global_default {
            if canonical_dedup_key(Path::new(def_p)) == target_key {
                cfg.global_default = None;
            }
        }

        self.update_config(cfg)?;
        Ok(())
    }

    /// 设置全局默认 Java（传 `None` 表示按 Minecraft 版本规则自动选择）。
    pub fn set_global_default(
        &self,
        selection: Option<JavaSelectionRef>,
    ) -> Result<JavaRuntimeConfig, JavaRuntimeError> {
        if let Some(ref sel) = selection {
            let runtimes = self.list_runtimes();
            let matched = match sel {
                JavaSelectionRef::ManagedId(id) => runtimes.iter().find(|r| &r.id == id),
                JavaSelectionRef::ManualPath(p) => {
                    runtimes.iter().find(|r| paths_equal(&r.path, p))
                }
            };
            let runtime = matched.ok_or_else(|| {
                JavaRuntimeError::new("无法设为默认：目标 Java 运行时不存在或尚未添加")
            })?;
            if runtime.verification_status != VerificationStatus::Verified {
                return Err(JavaRuntimeError::new(
                    "无法设为默认：该 Java 运行时未通过验证，禁止作为可用运行时。",
                ));
            }
            if runtime.arch != self.target_platform.arch
                || (self.target_platform.arch.is_64bit() && !runtime.is_64bit)
            {
                return Err(JavaRuntimeError::new(format!(
                    "无法设为默认：该 Java 架构（{}）与当前平台（{}）不匹配。",
                    runtime.arch.as_str(),
                    self.target_platform.arch.as_str()
                )));
            }
        }

        let mut cfg = self.get_config();
        cfg.global_default = selection;
        self.update_config(cfg)
    }

    pub fn get_instance_override(&self, instance_id: &str) -> Option<InstanceJavaOverride> {
        let cfg = self.config.read().unwrap();
        cfg.get_override(instance_id)
    }

    pub fn set_instance_override(
        &self,
        instance_id: String,
        override_cfg: Option<InstanceJavaOverride>,
    ) -> Result<JavaRuntimeConfig, JavaRuntimeError> {
        let mut cfg = self.get_config();
        cfg.set_override(instance_id, override_cfg)
            .map_err(JavaRuntimeError::new)?;
        self.update_config(cfg)
    }

    /// 取消正在进行中的下载/安装任务。
    pub fn cancel_install(&self, task_id: &str) -> bool {
        let guard = self.active_tasks.lock().unwrap();
        if let Some(token) = guard.get(task_id) {
            token.cancel();
            true
        } else {
            false
        }
    }

    /// 按配置优先级下载并安装指定 Java 主版本；失败时自动回退到下一个已启用来源。
    /// 若指定 `preferred_provider_id`，则会将其排在首位尝试，失败后仍继续回退其余已启用来源。
    pub async fn install_major_version(
        &self,
        major_version: u32,
        preferred_provider_id: Option<&str>,
        task_id: Option<String>,
        progress_cb: Option<ProgressCallback>,
    ) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
        let cfg = self.get_config();
        let mut ordered_providers = cfg.enabled_providers_sorted();

        if let Some(pref_id) = preferred_provider_id {
            if let Some(pos) = ordered_providers.iter().position(|p| p.id == pref_id) {
                let item = ordered_providers.remove(pos);
                ordered_providers.insert(0, item);
            } else if let Some(found) = cfg.providers.iter().find(|p| p.id == pref_id) {
                ordered_providers.insert(0, found.clone());
            } else if self.providers.get(pref_id).is_some() {
                ordered_providers.insert(
                    0,
                    crate::java_runtime::config::ProviderConfig {
                        id: pref_id.to_string(),
                        enabled: true,
                        priority: 0,
                        custom_endpoint: None,
                    },
                );
            }
        }

        if ordered_providers.is_empty() {
            return Err(JavaRuntimeError::new(messages::err_no_enabled_provider(
                major_version,
            )));
        }

        let task_id = task_id.unwrap_or_else(|| {
            let ts = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            format!("java{major_version}-{ts}")
        });
        let cancel_token = CancelToken::new();
        {
            let mut map = self.active_tasks.lock().unwrap();
            map.insert(task_id.clone(), cancel_token.clone());
        }

        let result = self
            .run_install_with_fallback(
                major_version,
                &ordered_providers,
                &cfg,
                &task_id,
                &cancel_token,
                progress_cb.as_ref(),
            )
            .await;

        {
            let mut map = self.active_tasks.lock().unwrap();
            map.remove(&task_id);
        }

        result
    }

    async fn run_install_with_fallback(
        &self,
        major_version: u32,
        ordered_providers: &[crate::java_runtime::config::ProviderConfig],
        cfg: &JavaRuntimeConfig,
        task_id: &str,
        cancel_token: &CancelToken,
        progress_cb: Option<&ProgressCallback>,
    ) -> Result<JavaRuntimeEntry, JavaRuntimeError> {
        let mut error_summaries = Vec::new();
        let mut last_err: Option<JavaRuntimeError> = None;

        for p_cfg in ordered_providers {
            if cancel_token.is_cancelled() {
                return Err(JavaRuntimeError::new(format!(
                    "已取消 Java {major_version} 的下载安装任务"
                ))
                .mark_cancelled());
            }

            let Some(provider) = self.providers.get(&p_cfg.id) else {
                error_summaries.push(format!("未注册的来源：{}", p_cfg.id));
                continue;
            };

            let ctx = ProviderQueryContext {
                custom_endpoint: p_cfg.custom_endpoint.clone(),
                allow_local_http_for_tests: self.allow_local_http_for_tests,
            };

            let builds = match provider
                .query_builds(
                    major_version,
                    self.target_platform,
                    &self.http_client,
                    &cfg.mirror,
                    &ctx,
                )
                .await
            {
                Ok(b) if !b.is_empty() => b,
                Ok(_) => {
                    let msg = messages::err_no_matching_build(
                        provider.display_name(),
                        major_version,
                        &self.target_platform.label(),
                    );
                    error_summaries.push(msg.clone());
                    last_err = Some(JavaRuntimeError::new(msg));
                    continue;
                }
                Err(e) => {
                    error_summaries.push(e.message.clone());
                    last_err = Some(e);
                    continue;
                }
            };

            let build = &builds[0];
            match install_build_package(
                &self.http_client,
                build,
                &cfg.managed_dir_path(),
                &cfg.mirror,
                task_id,
                cancel_token,
                progress_cb,
                self.verifier.as_ref(),
                self.allow_local_http_for_tests,
            )
            .await
            {
                Ok(entry) => return Ok(entry),
                Err(e) => {
                    if e.cancelled {
                        return Err(e);
                    }
                    error_summaries.push(e.message.clone());
                    last_err = Some(e);
                    // 继续回退到下一个已启用的来源
                }
            }
        }

        let mut combined = JavaRuntimeError::new(messages::err_all_providers_failed(
            major_version,
            &error_summaries,
        ));
        if let Some(last) = last_err {
            combined.provider_id = last.provider_id;
            combined.stage = last.stage;
            combined.http_status = last.http_status;
            combined.checksum_failed = last.checksum_failed;
        }
        Err(combined)
    }

    /// 卸载由本启动器托管安装的 Java 运行时。
    ///
    /// 安全保护（四重校验）：
    /// 1. 目标必须被识别为 `is_managed == true` 且 `origin == RuntimeOrigin::Managed`；
    /// 2. 目标目录必须严格位于 `managed_install_dir` 内部（规范化前缀检查）；
    /// 3. 目标目录内必须存在 `.tmcl-managed-runtime.json` 且标记 ID 一致；
    /// 4. 绝不允许删除系统安装、环境变量发现或用户手动指定的 Java。
    pub fn uninstall_managed_runtime(
        &self,
        runtime_id_or_path: &str,
    ) -> Result<(), JavaRuntimeError> {
        let cfg = self.get_config();
        let runtimes = self.list_runtimes();

        let target = runtimes
            .iter()
            .find(|r| r.id == runtime_id_or_path || paths_equal(&r.path, runtime_id_or_path))
            .ok_or_else(|| {
                JavaRuntimeError::new(messages::err_uninstall_not_managed(runtime_id_or_path))
            })?;

        if !target.is_managed || target.origin != RuntimeOrigin::Managed {
            return Err(JavaRuntimeError::new(messages::err_uninstall_not_managed(
                &target.path,
            )));
        }

        let managed_root = cfg.managed_dir_path();
        let managed_root_canon = fs::canonicalize(&managed_root).map_err(|_| {
            JavaRuntimeError::new(messages::err_uninstall_outside_managed_dir(&target.path))
        })?;

        let candidate_dir = managed_root.join(&target.id);
        let target_dir_canon = fs::canonicalize(&candidate_dir).map_err(|_| {
            JavaRuntimeError::new(messages::err_uninstall_outside_managed_dir(
                &candidate_dir.to_string_lossy(),
            ))
        })?;

        if !target_dir_canon.starts_with(&managed_root_canon)
            || target_dir_canon == managed_root_canon
        {
            return Err(JavaRuntimeError::new(
                messages::err_uninstall_outside_managed_dir(&target_dir_canon.to_string_lossy()),
            ));
        }

        let marker_path = target_dir_canon.join(MANAGED_MARKER_FILE);
        let marker_raw = fs::read_to_string(&marker_path).map_err(|_| {
            JavaRuntimeError::new(messages::err_uninstall_not_managed(&target.path))
        })?;
        let marker: ManagedRuntimeMarker = serde_json::from_str(&marker_raw).map_err(|_| {
            JavaRuntimeError::new(messages::err_uninstall_not_managed(&target.path))
        })?;
        if marker.id != target.id {
            return Err(JavaRuntimeError::new(messages::err_uninstall_not_managed(
                &target.path,
            )));
        }

        fs::remove_dir_all(&target_dir_canon)
            .map_err(|e| JavaRuntimeError::new(format!("删除托管 Java 目录失败：{e}")))?;

        // 清理全局默认与实例覆盖中对该托管 ID 的引用
        let mut next_cfg = cfg;
        let mut changed = false;
        if next_cfg.global_default == Some(JavaSelectionRef::ManagedId(target.id.clone())) {
            next_cfg.global_default = None;
            changed = true;
        }
        for ov in next_cfg.instance_overrides.values_mut() {
            if ov.selection == Some(JavaSelectionRef::ManagedId(target.id.clone())) {
                ov.selection = None;
                changed = true;
            }
        }
        if changed {
            let _ = self.update_config(next_cfg);
        }

        Ok(())
    }

    /// 仅执行 Minecraft 版本 → Java 主版本规则查询。
    pub fn match_minecraft_version(
        &self,
        mc_version: &str,
        loader: Option<&str>,
    ) -> VersionMatchResult {
        let cfg = self.get_config();
        match_minecraft_version(mc_version, loader, &cfg.version_rules)
    }

    /// 完整解析流程：为某个 Minecraft 版本 / 实例选出最终可执行的 Java 运行时。
    /// 优先级：
    /// 1. 请求强制指定路径（`forced_path`）
    /// 2. 请求强制指定主版本（`forced_major`）
    /// 3. 实例级覆写配置（`instance_overrides[instance_id]`）
    /// 4. 规则匹配目标主版本 → 若全局默认兼容则复用全局默认
    /// 5. 复用本机/已托管的兼容 64 位运行时（绝不重复下载）
    /// 6. 若仍缺失且开启 `auto_download`（且非 `dry_run`），按来源优先级自动下载
    pub async fn resolve_java_for_minecraft(
        &self,
        req: &JavaResolveRequest,
        progress_cb: Option<ProgressCallback>,
    ) -> Result<ResolvedJavaResult, JavaRuntimeError> {
        let cfg = self.get_config();
        let dry_run = req.dry_run.unwrap_or(false);
        let matched_rule = match_minecraft_version(
            &req.minecraft_version,
            req.loader.as_deref(),
            &cfg.version_rules,
        );

        // 1. 强制指定具体 java.exe 路径
        if let Some(ref forced_path) = req.forced_path {
            let entry = validate_manual_java_path(forced_path, self.target_platform)?;
            let major = entry
                .major_version
                .unwrap_or(matched_rule.recommended_major);
            return Ok(ResolvedJavaResult {
                summary: format!("使用强制指定的 Java 路径：{}", entry.path),
                runtime: entry,
                required_major: major,
                compatible_majors: vec![major],
                resolution_source: ResolutionSource::ForcedPath,
                matched_rule: Some(matched_rule),
            });
        }

        let runtimes = self.list_runtimes();

        // 2. 强制指定 Java 主版本
        if let Some(forced_major) = req.forced_major {
            if let Some(reused) = pick_best_compatible(
                &runtimes,
                forced_major,
                &[forced_major],
                self.target_platform,
            ) {
                return Ok(ResolvedJavaResult {
                    summary: format!(
                        "复用已有 Java {forced_major}（强制主版本）：{}",
                        reused.path
                    ),
                    runtime: reused,
                    required_major: forced_major,
                    compatible_majors: vec![forced_major],
                    resolution_source: ResolutionSource::ForcedMajorReused,
                    matched_rule: Some(matched_rule),
                });
            }
            if cfg.auto_download && !dry_run {
                let installed = self
                    .install_major_version(forced_major, None, None, progress_cb)
                    .await?;
                return Ok(ResolvedJavaResult {
                    summary: format!(
                        "已自动下载并启用强制指定的 Java {forced_major}：{}",
                        installed.path
                    ),
                    runtime: installed,
                    required_major: forced_major,
                    compatible_majors: vec![forced_major],
                    resolution_source: ResolutionSource::ForcedMajorDownloaded,
                    matched_rule: Some(matched_rule),
                });
            }
            return Err(JavaRuntimeError::new(
                messages::err_forced_major_unavailable(forced_major),
            ));
        }

        // 3. 实例级覆盖配置
        if let Some(ref inst_id) = req.instance_id {
            if let Some(ov) = cfg.instance_overrides.get(inst_id) {
                if !ov.use_global_default {
                    if let Some(ref sel) = ov.selection {
                        if let Some(rt) =
                            find_valid_by_selection(sel, &runtimes, self.target_platform)
                        {
                            let maj = rt.major_version.unwrap_or(matched_rule.recommended_major);
                            return Ok(ResolvedJavaResult {
                                summary: format!("使用实例「{inst_id}」专属覆盖 Java：{}", rt.path),
                                runtime: rt,
                                required_major: maj,
                                compatible_majors: vec![maj],
                                resolution_source: ResolutionSource::InstanceOverride,
                                matched_rule: Some(matched_rule),
                            });
                        }
                    }
                    if let Some(ov_major) = ov.forced_major {
                        if let Some(reused) = pick_best_compatible(
                            &runtimes,
                            ov_major,
                            &[ov_major],
                            self.target_platform,
                        ) {
                            return Ok(ResolvedJavaResult {
                                summary: format!(
                                    "使用实例「{inst_id}」指定主版本 Java {ov_major}：{}",
                                    reused.path
                                ),
                                runtime: reused,
                                required_major: ov_major,
                                compatible_majors: vec![ov_major],
                                resolution_source: ResolutionSource::InstanceOverride,
                                matched_rule: Some(matched_rule),
                            });
                        }
                        if cfg.auto_download && !dry_run {
                            let installed = self
                                .install_major_version(ov_major, None, None, progress_cb)
                                .await?;
                            return Ok(ResolvedJavaResult {
                                summary: format!(
                                    "已为实例「{inst_id}」自动下载 Java {ov_major}：{}",
                                    installed.path
                                ),
                                runtime: installed,
                                required_major: ov_major,
                                compatible_majors: vec![ov_major],
                                resolution_source: ResolutionSource::AutoDownloaded,
                                matched_rule: Some(matched_rule),
                            });
                        }
                        return Err(JavaRuntimeError::new(
                            messages::err_forced_major_unavailable(ov_major),
                        ));
                    }
                }
            }
        }

        // 4. 若全局默认 Java 兼容当前 Minecraft 所需主版本，优先使用全局默认
        if let Some(ref global_sel) = cfg.global_default {
            if let Some(rt) = find_valid_by_selection(global_sel, &runtimes, self.target_platform) {
                if let Some(maj) = rt.major_version {
                    if matched_rule.compatible_majors.contains(&maj) {
                        return Ok(ResolvedJavaResult {
                            summary: format!("复用全局默认 Java {maj}：{}", rt.path),
                            runtime: rt,
                            required_major: matched_rule.recommended_major,
                            compatible_majors: matched_rule.compatible_majors.clone(),
                            resolution_source: ResolutionSource::GlobalDefault,
                            matched_rule: Some(matched_rule),
                        });
                    }
                }
            }
        }

        // 5. 复用本机或已托管的兼容运行时（不重复下载）
        if let Some(reused) = pick_best_compatible(
            &runtimes,
            matched_rule.recommended_major,
            &matched_rule.compatible_majors,
            self.target_platform,
        ) {
            return Ok(ResolvedJavaResult {
                summary: format!(
                    "复用已有兼容 Java {}（{}）：{}",
                    reused
                        .major_version
                        .unwrap_or(matched_rule.recommended_major),
                    reused.source_detail,
                    reused.path
                ),
                runtime: reused,
                required_major: matched_rule.recommended_major,
                compatible_majors: matched_rule.compatible_majors.clone(),
                resolution_source: ResolutionSource::LocalReused,
                matched_rule: Some(matched_rule),
            });
        }

        // 6. 没有兼容 Java 且开启自动下载 → 按来源优先级自动下载
        if cfg.auto_download && !dry_run {
            let installed = self
                .install_major_version(matched_rule.recommended_major, None, None, progress_cb)
                .await?;
            return Ok(ResolvedJavaResult {
                summary: format!(
                    "本机无兼容运行时，已自动下载并验证 Java {}：{}",
                    matched_rule.recommended_major, installed.path
                ),
                runtime: installed,
                required_major: matched_rule.recommended_major,
                compatible_majors: matched_rule.compatible_majors.clone(),
                resolution_source: ResolutionSource::AutoDownloaded,
                matched_rule: Some(matched_rule),
            });
        }

        Err(JavaRuntimeError::new(messages::err_no_compatible_java(
            &req.minecraft_version,
            matched_rule.recommended_major,
        )))
    }
}

fn is_selection_match(selection: Option<&JavaSelectionRef>, entry: &JavaRuntimeEntry) -> bool {
    match selection {
        Some(JavaSelectionRef::ManagedId(id)) => entry.id == *id,
        Some(JavaSelectionRef::ManualPath(path)) => paths_equal(&entry.path, path),
        None => false,
    }
}

fn find_valid_by_selection(
    selection: &JavaSelectionRef,
    runtimes: &[JavaRuntimeEntry],
    platform: PlatformTarget,
) -> Option<JavaRuntimeEntry> {
    let found = match selection {
        JavaSelectionRef::ManagedId(id) => runtimes.iter().find(|r| &r.id == id).cloned(),
        JavaSelectionRef::ManualPath(p) => runtimes
            .iter()
            .find(|r| paths_equal(&r.path, p))
            .cloned()
            .or_else(|| {
                let candidate = Path::new(p);
                if candidate.is_file() {
                    Some(probe_java_executable(
                        candidate,
                        RuntimeOrigin::Manual,
                        "手动指定".to_string(),
                        None,
                    ))
                } else {
                    None
                }
            }),
    }?;

    if found.verification_status == VerificationStatus::Verified
        && found.arch == platform.arch
        && (!platform.arch.is_64bit() || found.is_64bit)
    {
        Some(found)
    } else {
        None
    }
}

fn pick_best_compatible(
    runtimes: &[JavaRuntimeEntry],
    recommended_major: u32,
    compatible_majors: &[u32],
    platform: PlatformTarget,
) -> Option<JavaRuntimeEntry> {
    let mut candidates: Vec<&JavaRuntimeEntry> = runtimes
        .iter()
        .filter(|r| {
            r.verification_status == VerificationStatus::Verified
                && r.arch == platform.arch
                && (!platform.arch.is_64bit() || r.is_64bit)
                && r.major_version
                    .is_some_and(|m| compatible_majors.contains(&m))
        })
        .collect();

    // 排序优先级：精确命中 recommended_major → 已托管优先 → 手动优先 → 版本字符串较新
    candidates.sort_by(|a, b| {
        let a_exact = a.major_version == Some(recommended_major);
        let b_exact = b.major_version == Some(recommended_major);
        b_exact
            .cmp(&a_exact)
            .then_with(|| b.is_managed.cmp(&a.is_managed))
            .then_with(|| {
                (b.origin == RuntimeOrigin::Manual).cmp(&(a.origin == RuntimeOrigin::Manual))
            })
            .then_with(|| b.full_version.cmp(&a.full_version))
    });

    candidates.first().copied().cloned()
}

fn paths_equal(a: &str, b: &str) -> bool {
    let na = canonical_dedup_key(Path::new(a));
    let nb = canonical_dedup_key(Path::new(b));
    na == nb
        || normalize_display_path(Path::new(a))
            .eq_ignore_ascii_case(&normalize_display_path(Path::new(b)))
}
