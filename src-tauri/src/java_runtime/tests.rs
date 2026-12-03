use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use zip::write::SimpleFileOptions;

use crate::java_runtime::config::{
    InstanceJavaOverride, JavaRuntimeConfig, JavaSelectionRef, MANAGED_MARKER_FILE,
    ManagedRuntimeMarker, MirrorConfig, MirrorMode, MirrorRule, ProviderConfig,
};
use crate::java_runtime::installer::{
    RuntimeVerifier, extract_zip_safely, validate_relative_path, verify_file_checksum,
};
use crate::java_runtime::manager::JavaRuntimeManager;
use crate::java_runtime::mirror::{resolve_candidate_urls, validate_download_url};
use crate::java_runtime::probe::{
    DiscoveryCandidate, deduplicate_candidates, parse_java_major_version, parse_java_probe_output,
    probe_java_executable, validate_manual_java_path,
};
use crate::java_runtime::provider::{JavaProvider, ProviderQueryContext, ProviderRegistry};
use crate::java_runtime::types::{
    ArchType, ChecksumAlgorithm, ChecksumSpec, InstallStage, JavaBuildPackage, JavaResolveRequest,
    JavaRuntimeEntry, JavaRuntimeError, PackageFormat, PlatformTarget, ProviderDescriptor,
    ResolutionSource, RuntimeKind, RuntimeOrigin, VerificationStatus,
};
use crate::java_runtime::version_match::{
    MinecraftJavaRule, default_version_rules, match_minecraft_version,
};

// ============================================================================
// 测试辅助工具：临时目录、真实 ZIP 生成、内嵌 Tokio HTTP 测试服务器、模拟 Verifier
// ============================================================================

fn unique_test_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "tmcl_java_test_{}_{}_{}",
        prefix,
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn create_zip_with_entries(entries: &[(&str, &[u8])]) -> (Vec<u8>, String) {
    let mut cursor = std::io::Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();
        for (name, content) in entries {
            zip.start_file(*name, opts).unwrap();
            zip.write_all(content).unwrap();
        }
        zip.finish().unwrap();
    }
    let bytes = cursor.into_inner();
    let mut hasher = Sha256::new();
    hasher.update(&bytes);
    let sha256 = hex::encode(hasher.finalize());
    (bytes, sha256)
}

/// 轻量级本地 HTTP 服务器，用于验证真实 reqwest 下载、HTTP 错误码与来源回退。
async fn start_mock_http_server(routes: HashMap<String, (u16, Vec<u8>)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let routes = Arc::new(routes);

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut buf = [0u8; 4096];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                let req = String::from_utf8_lossy(&buf[..n]);
                let path = req
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/");

                let (status, body) = routes
                    .get(path)
                    .cloned()
                    .unwrap_or_else(|| (404, b"not found".to_vec()));
                let reason = match status {
                    200 => "OK",
                    500 => "Internal Server Error",
                    _ => "Not Found",
                };
                let header = format!(
                    "HTTP/1.1 {status} {reason}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = socket.write_all(header.as_bytes()).await;
                let _ = socket.write_all(&body).await;
            });
        }
    });

    format!("http://{addr}")
}

/// 仅用于快速单测的替身验证器（避免在单测中下载 150MB 真实 JDK）。
struct MockJavaVerifier {
    arch: ArchType,
    is_64bit: bool,
}

impl RuntimeVerifier for MockJavaVerifier {
    fn verify_installed(
        &self,
        java_exe: &Path,
        marker: ManagedRuntimeMarker,
        source_detail: String,
    ) -> JavaRuntimeEntry {
        JavaRuntimeEntry {
            id: marker.id,
            path: java_exe.to_string_lossy().to_string(),
            home_dir: java_exe
                .parent()
                .and_then(|p| p.parent())
                .map(|p| p.to_string_lossy().to_string()),
            major_version: Some(marker.major_version),
            full_version: marker.full_version,
            vendor: marker.provider_name,
            arch: self.arch,
            is_64bit: self.is_64bit,
            runtime_kind: RuntimeKind::Jre,
            origin: RuntimeOrigin::Managed,
            source_detail,
            provider_id: Some(marker.provider_id),
            verification_status: VerificationStatus::Verified,
            verification_error: None,
            is_managed: true,
            is_default: false,
            installed_at: Some(marker.installed_at),
        }
    }
}

struct MockStaticProvider {
    id: String,
    display_name: String,
    download_url: String,
    checksum_sha256: String,
    file_size: u64,
    fail_query_with_http: Option<u16>,
    calls: Arc<Mutex<Vec<String>>>,
}

#[async_trait]
impl JavaProvider for MockStaticProvider {
    fn id(&self) -> &str {
        &self.id
    }

    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn descriptor(&self) -> ProviderDescriptor {
        ProviderDescriptor {
            id: self.id.clone(),
            display_name: self.display_name.clone(),
            description: "测试用 Mock Provider".to_string(),
            supported_platforms: vec![PlatformTarget::windows_x64()],
            supported_majors: vec![8, 17, 21],
            documentation_url: "https://example.invalid".to_string(),
            default_enabled: true,
            optional: false,
        }
    }

    async fn query_builds(
        &self,
        major_version: u32,
        platform: PlatformTarget,
        _client: &reqwest::Client,
        _mirrors: &MirrorConfig,
        _ctx: &ProviderQueryContext,
    ) -> Result<Vec<JavaBuildPackage>, JavaRuntimeError> {
        self.calls
            .lock()
            .unwrap()
            .push(format!("{}:{major_version}", self.id));

        if let Some(code) = self.fail_query_with_http {
            return Err(JavaRuntimeError::with_context(
                &self.id,
                InstallStage::QueryMetadata,
                format!("模拟 HTTP {code} 错误"),
            )
            .with_http_status(code));
        }

        Ok(vec![JavaBuildPackage {
            provider_id: self.id.clone(),
            provider_name: self.display_name.clone(),
            supported_platforms: vec![platform],
            platform,
            major_version,
            full_version: format!("{major_version}.0.99+1"),
            release_name: format!("mock-{major_version}.0.99"),
            runtime_kind: RuntimeKind::Jre,
            download_url: self.download_url.clone(),
            checksum: ChecksumSpec {
                algorithm: ChecksumAlgorithm::Sha256,
                value: self.checksum_sha256.clone(),
            },
            file_size: self.file_size,
            format: PackageFormat::ZipArchive,
            component: None,
        }])
    }
}

// ============================================================================
// 1. 版本匹配规则测试（默认规则 + 自定义可配置规则）
// ============================================================================

#[test]
fn test_version_matching_default_rules() {
    let rules = default_version_rules();

    assert_eq!(
        match_minecraft_version("1.7.10", Some("forge"), &rules).recommended_major,
        8
    );
    assert_eq!(
        match_minecraft_version("1.8.9", None, &rules).recommended_major,
        8
    );
    assert_eq!(
        match_minecraft_version("1.12.2", Some("forge"), &rules).recommended_major,
        8
    );
    assert_eq!(
        match_minecraft_version("1.16.5", None, &rules).recommended_major,
        8
    );

    // 1.17 推荐 17，兼容 16 与 17
    let m17 = match_minecraft_version("1.17.1", None, &rules);
    assert_eq!(m17.recommended_major, 17);
    assert!(m17.compatible_majors.contains(&16));
    assert!(m17.compatible_majors.contains(&17));

    assert_eq!(
        match_minecraft_version("1.18.2", None, &rules).recommended_major,
        17
    );
    assert_eq!(
        match_minecraft_version("1.19.4", Some("fabric"), &rules).recommended_major,
        17
    );
    assert_eq!(
        match_minecraft_version("1.20.1", Some("forge"), &rules).recommended_major,
        17
    );
    assert_eq!(
        match_minecraft_version("1.20.4", None, &rules).recommended_major,
        17
    );

    // 1.20.5+ 及 24w14a 起要求 Java 21
    assert_eq!(
        match_minecraft_version("1.20.5", None, &rules).recommended_major,
        21
    );
    assert_eq!(
        match_minecraft_version("1.20.5-pre1", None, &rules).recommended_major,
        21
    );
    assert_eq!(
        match_minecraft_version("1.21.4", Some("neoforge"), &rules).recommended_major,
        21
    );
    assert_eq!(
        match_minecraft_version("24w14a", None, &rules).recommended_major,
        21
    );
    assert_eq!(
        match_minecraft_version("21w44a", None, &rules).recommended_major,
        17
    );
    assert_eq!(
        match_minecraft_version("20w17a", None, &rules).recommended_major,
        8
    );

    // 26.1+ 要求 Java 25
    assert_eq!(
        match_minecraft_version("26.1", None, &rules).recommended_major,
        25
    );
}

#[test]
fn test_version_matching_custom_configurable_rule() {
    let mut rules = default_version_rules();
    // 在规则表顶部插入一条自定义覆盖规则：指定 1.12.2 + fabric 使用 Java 17
    rules.insert(
        0,
        MinecraftJavaRule {
            id: "custom-1.12.2-test".to_string(),
            description: "自定义测试规则".to_string(),
            loaders: vec!["fabric".to_string()],
            min_version: Some("1.12".to_string()),
            max_version_exclusive: Some("1.13".to_string()),
            min_snapshot: None,
            max_snapshot_exclusive: None,
            recommended_major: 17,
            compatible_majors: vec![17],
            reference_source: "用户自定义配置".to_string(),
        },
    );

    assert_eq!(
        match_minecraft_version("1.12.2", Some("fabric"), &rules).recommended_major,
        17
    );
    // Forge 不匹配上述自定义规则，仍命中默认 Java 8
    assert_eq!(
        match_minecraft_version("1.12.2", Some("forge"), &rules).recommended_major,
        8
    );
}

// ============================================================================
// 2. 镜像加速层与 HTTPS 安全策略测试
// ============================================================================

#[test]
fn test_mirror_url_resolution_and_https_enforcement() {
    let official =
        "https://github.com/adoptium/temurin21-binaries/releases/download/jdk-21/app.zip";
    let cfg_fallback = MirrorConfig {
        enabled: true,
        mode: MirrorMode::FallbackOnly,
        rules: vec![MirrorRule {
            name: "GitHub 镜像".to_string(),
            enabled: true,
            provider_ids: vec!["adoptium".to_string()],
            match_prefix: "https://github.com/adoptium/".to_string(),
            replace_prefix: None,
            mirror_root: Some("https://mirror.example.cn/gh/{path}".to_string()),
        }],
    };
    let urls = resolve_candidate_urls(official, "adoptium", &cfg_fallback);
    assert_eq!(urls.len(), 2);
    assert_eq!(urls[0], official);
    assert_eq!(
        urls[1],
        "https://mirror.example.cn/gh/adoptium/temurin21-binaries/releases/download/jdk-21/app.zip"
    );

    // 切换为镜像优先
    let cfg_prefer = MirrorConfig {
        mode: MirrorMode::PreferMirror,
        ..cfg_fallback
    };
    let urls_pref = resolve_candidate_urls(official, "adoptium", &cfg_prefer);
    assert_eq!(urls_pref[0], urls[1]);
    assert_eq!(urls_pref[1], official);

    // 生产环境强制 HTTPS，拒绝明文 http://
    let http_err = validate_download_url(
        "http://example.com/java.zip",
        "adoptium",
        InstallStage::Downloading,
        false,
    );
    assert!(http_err.is_err());
    assert!(http_err.unwrap_err().message.contains("HTTPS"));
}

// ============================================================================
// 3. 路径扫描去重、输出解析、无效手动路径拒绝
// ============================================================================

#[test]
fn test_probe_output_parsing_java_8_and_21() {
    let sample_21 = r#"
    java.home = C:\Program Files\Microsoft\jdk-21.0.3.9-hotspot
    java.runtime.version = 21.0.3+9-LTS
    java.vendor = Microsoft
    java.version = 21.0.3
    os.arch = amd64
    sun.arch.data.model = 64
openjdk version "21.0.3" 2024-04-16 LTS
OpenJDK 64-Bit Server VM Microsoft-9388422 (build 21.0.3+9-LTS, mixed mode, sharing)
"#;
    let parsed21 = parse_java_probe_output(sample_21, Path::new("C:\\jdk21\\bin\\java.exe"));
    assert_eq!(parsed21.major_version, Some(21));
    assert_eq!(parsed21.vendor, "Microsoft");
    assert_eq!(parsed21.arch, ArchType::X64);
    assert!(parsed21.is_64bit);

    let sample_8_32bit = r#"
    java.version = 1.8.0_382
    java.vendor = Azul Systems, Inc.
    os.arch = x86
    sun.arch.data.model = 32
openjdk version "1.8.0_382"
OpenJDK Client VM (build 25.382-b05, mixed mode)
"#;
    let parsed8 = parse_java_probe_output(sample_8_32bit, Path::new("C:\\jre8\\bin\\java.exe"));
    assert_eq!(parsed8.major_version, Some(8));
    assert_eq!(parsed8.arch, ArchType::X86);
    assert!(!parsed8.is_64bit);

    assert_eq!(parse_java_major_version("1.8.0_402"), Some(8));
    assert_eq!(parse_java_major_version("17.0.12+7"), Some(17));
    assert_eq!(parse_java_major_version("21.0.5"), Some(21));
    assert_eq!(parse_java_major_version("invalid"), None);
}

#[test]
fn test_path_scanning_deduplication() {
    let dir = unique_test_dir("dedup");
    let bin_dir = dir.join("bin");
    fs::create_dir_all(&bin_dir).unwrap();
    let java_file = bin_dir.join(if cfg!(windows) { "java.exe" } else { "java" });
    fs::write(&java_file, b"stub").unwrap();

    // 同一路径以不同写法、不同来源加入候选列表
    let alt_path = PathBuf::from(java_file.to_string_lossy().replace('\\', "/"));
    let candidates = vec![
        DiscoveryCandidate {
            path: java_file.clone(),
            origin: RuntimeOrigin::LocalScan,
            source_detail: "目录扫描".to_string(),
            managed_marker: None,
        },
        DiscoveryCandidate {
            path: alt_path,
            origin: RuntimeOrigin::LocalEnv,
            source_detail: "PATH".to_string(),
            managed_marker: None,
        },
        DiscoveryCandidate {
            path: java_file.clone(),
            origin: RuntimeOrigin::Manual,
            source_detail: "手动指定".to_string(),
            managed_marker: None,
        },
    ];

    let deduped = deduplicate_candidates(candidates);
    assert_eq!(deduped.len(), 1, "同一路径绝对不能重复列出");
    // 优先级更高的来源（Manual > LocalEnv > LocalScan）应被保留
    assert_eq!(deduped[0].origin, RuntimeOrigin::Manual);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_reject_invalid_manual_paths() {
    let dir = unique_test_dir("invalid_manual");

    // 1. 不存在的路径
    let err_missing = validate_manual_java_path(
        &dir.join("nonexistent\\bin\\java.exe").to_string_lossy(),
        PlatformTarget::windows_x64(),
    );
    assert!(err_missing.is_err());

    // 2. 传入目录而非文件
    let err_dir = validate_manual_java_path(&dir.to_string_lossy(), PlatformTarget::windows_x64());
    assert!(err_dir.is_err());

    // 3. 文件名不是 java.exe
    let not_java = dir.join("notepad.exe");
    fs::write(&not_java, b"not a jvm").unwrap();
    let err_name =
        validate_manual_java_path(&not_java.to_string_lossy(), PlatformTarget::windows_x64());
    assert!(err_name.is_err());

    // 4. 名为 java.exe 但内容损坏/无法执行，应标记为 Unverified 并被拒绝
    let fake_java = dir.join(if cfg!(windows) { "java.exe" } else { "java" });
    fs::write(&fake_java, b"this is not a valid PE binary").unwrap();
    let probed = probe_java_executable(
        &fake_java,
        RuntimeOrigin::Manual,
        "手动指定".to_string(),
        None,
    );
    assert_eq!(probed.verification_status, VerificationStatus::Unverified);
    let err_fake =
        validate_manual_java_path(&fake_java.to_string_lossy(), PlatformTarget::windows_x64());
    assert!(err_fake.is_err());

    let _ = fs::remove_dir_all(&dir);
}

// ============================================================================
// 4. ZIP 路径穿越防护与校验和验证测试
// ============================================================================

#[test]
fn test_zip_slip_path_traversal_blocked() {
    let dir = unique_test_dir("zip_slip");
    let archive_path = dir.join("malicious.zip");
    let extract_dir = dir.join("out");
    fs::create_dir_all(&extract_dir).unwrap();

    // 构造含 `../escaped.txt` 的恶意 ZIP
    let (zip_bytes, _) = create_zip_with_entries(&[("../escaped.txt", b"pwned")]);
    fs::write(&archive_path, zip_bytes).unwrap();

    let res = extract_zip_safely(&archive_path, &extract_dir, "test-provider");
    assert!(res.is_err(), "包含 ../ 路径穿越的 ZIP 必须被安全拦截");
    assert!(!dir.join("escaped.txt").exists(), "越界文件绝对不能被写入");

    assert!(validate_relative_path("C:\\Windows\\System32\\evil.dll", "p").is_err());
    assert!(validate_relative_path("/etc/passwd", "p").is_err());
    assert!(validate_relative_path("bin/../../evil", "p").is_err());
    assert!(validate_relative_path("jdk-21/bin/java.exe", "p").is_ok());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_checksum_verification_failure_detection() {
    let dir = unique_test_dir("checksum");
    let file_path = dir.join("payload.zip");
    fs::write(&file_path, b"corrupted content").unwrap();

    let wrong = ChecksumSpec {
        algorithm: ChecksumAlgorithm::Sha256,
        value: "0000000000000000000000000000000000000000000000000000000000000000".to_string(),
    };
    let err = verify_file_checksum(&file_path, &wrong, "adoptium").unwrap_err();
    assert!(err.checksum_failed);
    assert_eq!(err.stage, Some(InstallStage::VerifyingChecksum));

    let _ = fs::remove_dir_all(&dir);
}

// ============================================================================
// 5. 集成测试：校验和失败删临时文件 + 主来源失败自动回退 + 优先级切换 + 多版本并存 + 卸载安全保护
// ============================================================================

#[tokio::test]
async fn test_checksum_failure_and_provider_fallback_and_priority_switch() {
    let data_dir = unique_test_dir("fallback");
    let bin_entry = if cfg!(windows) {
        "jdk-21.0.99-jre/bin/java.exe"
    } else {
        "jdk-21.0.99-jre/bin/java"
    };
    let (good_zip, good_sha256) = create_zip_with_entries(&[(bin_entry, b"mock-java-binary")]);
    let bad_zip = b"this archive is corrupted on wire".to_vec();

    let mut routes = HashMap::new();
    routes.insert("/bad.zip".to_string(), (200, bad_zip.clone()));
    routes.insert("/good.zip".to_string(), (200, good_zip.clone()));
    routes.insert("/fail500.zip".to_string(), (500, b"boom".to_vec()));
    let base_url = start_mock_http_server(routes).await;

    let call_log = Arc::new(Mutex::new(Vec::<String>::new()));

    // Provider A：下载内容损坏（SHA-256 不匹配）
    let prov_corrupt = Arc::new(MockStaticProvider {
        id: "provider-a-corrupt".to_string(),
        display_name: "损坏来源 A".to_string(),
        download_url: format!("{base_url}/bad.zip"),
        checksum_sha256: good_sha256.clone(),
        file_size: bad_zip.len() as u64,
        fail_query_with_http: None,
        calls: call_log.clone(),
    });
    // Provider B：元数据查询返回 HTTP 503
    let prov_http_err = Arc::new(MockStaticProvider {
        id: "provider-b-http503".to_string(),
        display_name: "故障来源 B".to_string(),
        download_url: format!("{base_url}/fail500.zip"),
        checksum_sha256: good_sha256.clone(),
        file_size: 10,
        fail_query_with_http: Some(503),
        calls: call_log.clone(),
    });
    // Provider C：正常可用来源
    let prov_good = Arc::new(MockStaticProvider {
        id: "provider-c-good".to_string(),
        display_name: "正常来源 C".to_string(),
        download_url: format!("{base_url}/good.zip"),
        checksum_sha256: good_sha256.clone(),
        file_size: good_zip.len() as u64,
        fail_query_with_http: None,
        calls: call_log.clone(),
    });

    let mut registry = ProviderRegistry::new();
    registry.register(prov_corrupt);
    registry.register(prov_http_err);
    registry.register(prov_good);

    let mut cfg = JavaRuntimeConfig::default_for_data_dir(&data_dir);
    cfg.providers = vec![
        ProviderConfig {
            id: "provider-a-corrupt".to_string(),
            enabled: true,
            priority: 1,
            custom_endpoint: None,
        },
        ProviderConfig {
            id: "provider-b-http503".to_string(),
            enabled: true,
            priority: 2,
            custom_endpoint: None,
        },
        ProviderConfig {
            id: "provider-c-good".to_string(),
            enabled: true,
            priority: 3,
            custom_endpoint: None,
        },
    ];

    let manager = JavaRuntimeManager::with_custom_components(
        data_dir.clone(),
        cfg,
        registry,
        reqwest::Client::builder().no_proxy().build().unwrap(),
        PlatformTarget::windows_x64(),
        Arc::new(MockJavaVerifier {
            arch: ArchType::X64,
            is_64bit: true,
        }),
        true,
        false,
    );

    // 场景 1：仅启用损坏来源 A → 必须失败，且不留任何可用运行时，暂存文件已被删除
    let mut cfg_only_corrupt = manager.get_config();
    cfg_only_corrupt.providers[1].enabled = false;
    cfg_only_corrupt.providers[2].enabled = false;
    manager.update_config(cfg_only_corrupt).unwrap();

    let err = manager
        .install_major_version(21, None, None, None)
        .await
        .unwrap_err();
    assert!(
        err.checksum_failed,
        "应明确报告校验和失败，实际错误：{}",
        err.message
    );
    assert!(
        manager.list_runtimes().is_empty(),
        "损坏文件绝不能被标记为可用运行时"
    );
    let staging_dir = manager.get_config().managed_dir_path().join(".staging");
    let staging_entries = fs::read_dir(&staging_dir).map(|rd| rd.count()).unwrap_or(0);
    assert_eq!(staging_entries, 0, "校验失败后必须删除临时文件");

    // 场景 2：开启全部 3 个来源（A 校验失败 → B HTTP 503 → 自动回退到 C 成功）
    call_log.lock().unwrap().clear();
    let mut cfg_all = manager.get_config();
    cfg_all.providers[0].enabled = true;
    cfg_all.providers[1].enabled = true;
    cfg_all.providers[2].enabled = true;
    manager.update_config(cfg_all).unwrap();

    let installed_21 = manager
        .install_major_version(21, None, None, None)
        .await
        .expect("应自动回退至来源 C 并安装成功");
    assert_eq!(installed_21.provider_id.as_deref(), Some("provider-c-good"));
    assert_eq!(installed_21.major_version, Some(21));
    assert!(installed_21.is_managed);

    let attempts = call_log.lock().unwrap().clone();
    assert_eq!(
        attempts,
        vec![
            "provider-a-corrupt:21",
            "provider-b-http503:21",
            "provider-c-good:21"
        ],
        "应严格按配置优先级尝试并依次回退"
    );

    // 场景 3：切换优先级（把正常来源 C 调为 priority=1），安装 Java 17 与 Java 8，验证 8/17/21 并存
    call_log.lock().unwrap().clear();
    let mut cfg_reordered = manager.get_config();
    cfg_reordered.providers[0].priority = 3;
    cfg_reordered.providers[2].priority = 1;
    manager.update_config(cfg_reordered).unwrap();

    let installed_17 = manager
        .install_major_version(17, None, None, None)
        .await
        .expect("Java 17 应直接命中高优先级来源 C");
    let installed_8 = manager
        .install_major_version(8, None, None, None)
        .await
        .expect("Java 8 应直接命中高优先级来源 C");

    assert_eq!(
        *call_log.lock().unwrap(),
        vec!["provider-c-good:17", "provider-c-good:8"],
        "提高来源 C 优先级后应直接命中，不再先请求 A/B"
    );

    let all_runtimes = manager.list_runtimes();
    assert_eq!(all_runtimes.len(), 3, "Java 8、17、21 必须可以同时并存");
    let majors: Vec<u32> = all_runtimes
        .iter()
        .filter_map(|r| r.major_version)
        .collect();
    assert!(majors.contains(&8) && majors.contains(&17) && majors.contains(&21));

    // 场景 4：已有兼容 Java 时解析应直接复用，不重复下载
    call_log.lock().unwrap().clear();
    let resolved = manager
        .resolve_java_for_minecraft(
            &JavaResolveRequest {
                minecraft_version: "1.21.4".to_string(),
                loader: Some("fabric".to_string()),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(resolved.resolution_source, ResolutionSource::LocalReused);
    assert_eq!(resolved.runtime.id, installed_21.id);
    assert!(
        call_log.lock().unwrap().is_empty(),
        "已有兼容运行时时绝不能重复触发下载"
    );

    // 场景 5：按实例覆盖（预留结构）生效验证
    manager
        .set_instance_override(
            "inst-legacy".to_string(),
            Some(InstanceJavaOverride {
                use_global_default: false,
                selection: Some(JavaSelectionRef::ManagedId(installed_8.id.clone())),
                forced_major: None,
            }),
        )
        .unwrap();
    let resolved_inst = manager
        .resolve_java_for_minecraft(
            &JavaResolveRequest {
                minecraft_version: "1.21.4".to_string(),
                instance_id: Some("inst-legacy".to_string()),
                ..Default::default()
            },
            None,
        )
        .await
        .unwrap();
    assert_eq!(
        resolved_inst.resolution_source,
        ResolutionSource::InstanceOverride
    );
    assert_eq!(resolved_inst.runtime.id, installed_8.id);

    // 场景 6：卸载托管运行时成功，且绝不删除非托管（系统/手动）Java
    let system_fake_dir = unique_test_dir("system_java_protected");
    let system_bin = system_fake_dir.join("bin");
    fs::create_dir_all(&system_bin).unwrap();
    let system_java = system_bin.join(if cfg!(windows) { "java.exe" } else { "java" });
    File::create(&system_java)
        .unwrap()
        .write_all(b"system-java")
        .unwrap();

    // 将外部路径写入 manual_paths（绕过验证仅用于模拟系统/手动 Java 在列表中的存在）
    let mut cfg_with_manual = manager.get_config();
    cfg_with_manual
        .manual_paths
        .push(system_java.to_string_lossy().to_string());
    manager.update_config(cfg_with_manual).unwrap();

    // 尝试卸载外部/非托管路径 → 必须拒绝，且磁盘文件完好无损！
    let uninstall_sys_err = manager.uninstall_managed_runtime(&system_java.to_string_lossy());
    assert!(
        uninstall_sys_err.is_err(),
        "严禁卸载系统或用户手动指定的 Java"
    );
    assert!(
        system_java.exists(),
        "拒绝卸载后，非托管 Java 文件必须完好存在"
    );

    // 正常卸载托管的 Java 17
    manager
        .uninstall_managed_runtime(&installed_17.id)
        .expect("托管的 Java 17 应允许卸载");
    assert!(
        !Path::new(&installed_17.path).exists(),
        "卸载后托管运行时目录应被删除"
    );
    // Java 8 与 21 仍完好无损
    assert!(Path::new(&installed_8.path).exists());
    assert!(Path::new(&installed_21.path).exists());

    // 防止篡改：若托管目录内缺少 .tmcl-managed-runtime.json 标记文件也必须拒绝卸载
    let java8_dir = manager
        .get_config()
        .managed_dir_path()
        .join(&installed_8.id);
    fs::remove_file(java8_dir.join(MANAGED_MARKER_FILE)).unwrap();
    assert!(
        manager.uninstall_managed_runtime(&installed_8.id).is_err(),
        "缺少托管标记文件时必须拒绝删除"
    );

    let _ = fs::remove_dir_all(&data_dir);
    let _ = fs::remove_dir_all(&system_fake_dir);
}

// ============================================================================
// 6. 真实本机 Java 探测验证（若测试宿主机安装了 Java，则端到端跑真实 java -version）
// ============================================================================

#[test]
fn test_real_local_java_discovery_and_probe_if_present() {
    let data_dir = unique_test_dir("real_probe");
    let manager = JavaRuntimeManager::new(data_dir.clone(), reqwest::Client::new());
    let discovered = manager.list_runtimes();

    // 验证不存在重复路径
    let mut seen_keys = std::collections::HashSet::new();
    for rt in &discovered {
        let key = crate::java_runtime::probe::canonical_dedup_key(Path::new(&rt.path));
        assert!(seen_keys.insert(key), "发现重复的 Java 路径：{}", rt.path);
    }

    // 如果当前机器装有至少一个 64 位已验证 Java，测试将其作为手动路径验证应通过
    if let Some(verified_x64) = discovered.iter().find(|r| {
        r.verification_status == VerificationStatus::Verified
            && r.arch == PlatformTarget::current().arch
            && r.is_64bit
    }) {
        let added = manager
            .add_manual_runtime(&verified_x64.path)
            .expect("本机已验证的 64 位 java.exe 作为手动路径应校验通过");
        assert_eq!(added.verification_status, VerificationStatus::Verified);
        assert!(added.major_version.is_some());
        assert!(added.is_64bit);

        // 严禁卸载该本机 Java
        assert!(manager.uninstall_managed_runtime(&added.path).is_err());
        assert!(Path::new(&verified_x64.path).exists());
    }

    let _ = fs::remove_dir_all(&data_dir);
}

// ============================================================================
// 7. 联网实测（默认 #[ignore]，可用 `cargo test -- --ignored --nocapture` 验证真实官方 API）
// ============================================================================

#[tokio::test]
#[ignore = "需要外网访问 Mojang / Eclipse Adoptium / Azul Zulu 官方 API"]
async fn test_live_official_providers_query_8_17_21() {
    let data_dir = unique_test_dir("live_providers");
    let client = reqwest::Client::builder()
        .user_agent("TMCL-Test/0.1.0")
        .build()
        .unwrap();
    let manager = JavaRuntimeManager::new(data_dir.clone(), client);

    for provider_id in ["mojang", "adoptium", "zulu"] {
        for major in [8u32, 17, 21] {
            let builds = manager
                .query_provider_builds(provider_id, major)
                .await
                .unwrap_or_else(|e| panic!("查询 {provider_id} Java {major} 失败: {e}"));
            assert!(
                !builds.is_empty(),
                "{provider_id} 应返回 Java {major} 的 Windows x64 构建"
            );
            let b = &builds[0];
            assert!(b.download_url.starts_with("https://"));
            assert!(!b.checksum.value.is_empty());
            assert!(b.file_size > 0);
            println!(
                "[LIVE OK] {provider_id} Java {major}: {} ({:?}, {} bytes, {}={})",
                b.full_version,
                b.runtime_kind,
                b.file_size,
                b.checksum.algorithm.as_str(),
                &b.checksum.value[..12.min(b.checksum.value.len())]
            );
        }
    }

    let _ = fs::remove_dir_all(&data_dir);
}
