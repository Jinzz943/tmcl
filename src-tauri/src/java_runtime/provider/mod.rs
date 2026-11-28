//! 可插拔的 Java/JRE 来源（Provider）抽象层与注册表。
//!
//! 新增一个下载来源只需实现 `JavaProvider` trait 并注册到 `ProviderRegistry`，
//! 无需修改上层 `JavaRuntimeManager` 或调用方核心流程。

pub mod adoptium;
pub mod mojang;
pub mod zulu;

use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde::de::DeserializeOwned;

use crate::java_runtime::config::MirrorConfig;
use crate::java_runtime::messages;
use crate::java_runtime::mirror::{resolve_candidate_urls, validate_download_url};
use crate::java_runtime::types::{
    InstallStage, JavaBuildPackage, JavaRuntimeError, PlatformTarget, ProviderDescriptor,
};

/// 查询上下文，允许按配置覆写端点或测试开关。
#[derive(Debug, Clone, Default)]
pub struct ProviderQueryContext {
    pub custom_endpoint: Option<String>,
    pub allow_local_http_for_tests: bool,
}

/// 可插拔的远程 Java 运行时来源接口。
#[async_trait]
pub trait JavaProvider: Send + Sync {
    /// 来源唯一标识（如 `"mojang"`、`"adoptium"`、`"zulu"`）
    fn id(&self) -> &str;

    /// 面向用户的显示名称
    fn display_name(&self) -> &str;

    /// 完整描述信息（支持平台、支持主版本、官方文档链接等）
    fn descriptor(&self) -> ProviderDescriptor;

    /// 查询指定主版本与平台的可下载构建列表（优先返回 JRE，若无则返回 JDK）。
    async fn query_builds(
        &self,
        major_version: u32,
        platform: PlatformTarget,
        client: &reqwest::Client,
        mirrors: &MirrorConfig,
        ctx: &ProviderQueryContext,
    ) -> Result<Vec<JavaBuildPackage>, JavaRuntimeError>;
}

/// Provider 注册表。
pub struct ProviderRegistry {
    providers: Vec<Arc<dyn JavaProvider>>,
    by_id: HashMap<String, Arc<dyn JavaProvider>>,
}

impl ProviderRegistry {
    pub fn new() -> Self {
        Self {
            providers: Vec::new(),
            by_id: HashMap::new(),
        }
    }

    /// 构建包含全部内置来源（Mojang 官方、Eclipse Adoptium Temurin、Azul Zulu）的默认注册表。
    pub fn with_default_providers() -> Self {
        let mut reg = Self::new();
        reg.register(Arc::new(mojang::MojangRuntimeProvider::new()));
        reg.register(Arc::new(adoptium::AdoptiumTemurinProvider::new()));
        reg.register(Arc::new(zulu::AzulZuluProvider::new()));
        reg
    }

    pub fn register(&mut self, provider: Arc<dyn JavaProvider>) {
        let id = provider.id().to_string();
        if let Some(pos) = self.providers.iter().position(|p| p.id() == id) {
            self.providers[pos] = provider.clone();
        } else {
            self.providers.push(provider.clone());
        }
        self.by_id.insert(id, provider);
    }

    pub fn get(&self, id: &str) -> Option<Arc<dyn JavaProvider>> {
        self.by_id.get(id).cloned()
    }

    pub fn descriptors(&self) -> Vec<ProviderDescriptor> {
        self.providers.iter().map(|p| p.descriptor()).collect()
    }
}

impl Default for ProviderRegistry {
    fn default() -> Self {
        Self::with_default_providers()
    }
}

/// 统一的元数据 JSON GET 请求辅助函数：支持镜像回退、HTTPS 校验与结构化中文错误。
pub async fn fetch_json_with_mirrors<T: DeserializeOwned>(
    client: &reqwest::Client,
    official_url: &str,
    provider_id: &str,
    mirrors: &MirrorConfig,
    allow_local_http: bool,
) -> Result<T, JavaRuntimeError> {
    let candidates = resolve_candidate_urls(official_url, provider_id, mirrors);
    let mut last_err: Option<JavaRuntimeError> = None;

    for candidate in candidates {
        let parsed = match validate_download_url(
            &candidate,
            provider_id,
            InstallStage::QueryMetadata,
            allow_local_http,
        ) {
            Ok(u) => u,
            Err(e) => {
                last_err = Some(e);
                continue;
            }
        };

        let resp = match client.get(parsed.as_str()).send().await {
            Ok(r) => r,
            Err(e) => {
                last_err = Some(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_network(provider_id, InstallStage::QueryMetadata, &e.to_string()),
                ));
                continue;
            }
        };

        let status = resp.status();
        if !status.is_success() {
            last_err = Some(
                JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_http_status(
                        provider_id,
                        InstallStage::QueryMetadata,
                        status.as_u16(),
                        parsed.as_str(),
                    ),
                )
                .with_http_status(status.as_u16()),
            );
            continue;
        }

        match resp.json::<T>().await {
            Ok(data) => return Ok(data),
            Err(e) => {
                last_err = Some(JavaRuntimeError::with_context(
                    provider_id,
                    InstallStage::QueryMetadata,
                    messages::err_metadata_parse(provider_id, &e.to_string()),
                ));
            }
        }
    }

    Err(last_err.unwrap_or_else(|| {
        JavaRuntimeError::with_context(
            provider_id,
            InstallStage::QueryMetadata,
            messages::err_network(provider_id, InstallStage::QueryMetadata, "无可用请求地址"),
        )
    }))
}
