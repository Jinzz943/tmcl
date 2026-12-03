use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use sha1::Digest as _;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::fetch::{ensure_file, validate_download_url, CancelToken};
use super::plan::{
    build_plan, library_allowed, maven_relative_path, parse_asset_index, parse_version_document,
    safe_join, validate_version_id, HostEnv,
};
use super::source::{
    candidate_urls, to_mirror_url, to_official_url, ClientDownloadConfig, DownloadProviderKind,
};
use super::{parse_manifest, ClientDownloadManager, DirectInstall, TaskRegistration};

fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = sha1::Sha1::new();
    hasher.update(bytes);
    hex::encode(hasher.finalize())
}

fn temp_dir(label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("tmcl-client-{label}-{nanos}"));
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn test_http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn spawn_mock(
    listener: TcpListener,
    routes: HashMap<String, (u16, Vec<u8>)>,
    hits: Arc<Mutex<HashMap<String, usize>>>,
) {
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let routes = routes.clone();
            let hits = hits.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 8192];
                let Ok(read) = socket.read(&mut buf).await else {
                    return;
                };
                let request = String::from_utf8_lossy(&buf[..read]);
                let path = request
                    .lines()
                    .next()
                    .and_then(|line| line.split_whitespace().nth(1))
                    .unwrap_or("/")
                    .split('?')
                    .next()
                    .unwrap_or("/");
                {
                    let mut hits = hits.lock().unwrap();
                    *hits.entry(path.to_string()).or_default() += 1;
                }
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
}

#[test]
fn rewrites_official_and_mirror_urls_without_crossing_host_boundaries() {
    let library =
        "https://libraries.minecraft.net/com/mojang/brigadier/1.0.17/brigadier-1.0.17.jar";
    let library_mirror =
        "https://bmclapi2.bangbang93.com/maven/com/mojang/brigadier/1.0.17/brigadier-1.0.17.jar";
    assert_eq!(to_mirror_url(library).as_deref(), Some(library_mirror));
    assert_eq!(to_official_url(library_mirror), library);

    let client = "https://piston-data.mojang.com/v1/objects/abc/client.jar";
    let client_mirror = "https://bmclapi2.bangbang93.com/v1/objects/abc/client.jar";
    assert_eq!(to_mirror_url(client).as_deref(), Some(client_mirror));
    assert_eq!(to_official_url(client_mirror), client);

    let asset = "https://resources.download.minecraft.net/ab/abcdef";
    assert_eq!(
        to_mirror_url(asset).as_deref(),
        Some("https://bmclapi2.bangbang93.com/assets/ab/abcdef")
    );
    assert_eq!(
        to_official_url("https://bmclapi2.bangbang93.com/assets/ab/abcdef"),
        asset
    );

    let manifest = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
    assert_eq!(
        to_mirror_url(manifest).as_deref(),
        Some("https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json")
    );
    assert_eq!(
        to_official_url("http://libraries.minecraft.net/com/example/a.jar"),
        "https://libraries.minecraft.net/com/example/a.jar"
    );
    assert!(to_mirror_url("https://piston-meta.mojang.com.evil.example/x").is_none());
    assert!(to_mirror_url("https://libraries.minecraft.net.evil/a").is_none());
    assert!(to_mirror_url("https://repo1.maven.org/maven2/com/example/a.jar").is_none());
}

#[test]
fn candidate_order_follows_provider_and_fallback() {
    let library =
        "https://libraries.minecraft.net/com/mojang/brigadier/1.0.17/brigadier-1.0.17.jar";
    let mirror =
        "https://bmclapi2.bangbang93.com/maven/com/mojang/brigadier/1.0.17/brigadier-1.0.17.jar";

    assert_eq!(
        candidate_urls(mirror, &ClientDownloadConfig::official()),
        vec![library.to_string()]
    );

    let mut mirror_config = ClientDownloadConfig {
        provider: DownloadProviderKind::Bmclapi,
        fallback_to_official: true,
    };
    assert_eq!(
        candidate_urls(library, &mirror_config),
        vec![mirror.to_string(), library.to_string()]
    );

    mirror_config.fallback_to_official = false;
    assert_eq!(
        candidate_urls(library, &mirror_config),
        vec![mirror.to_string()]
    );

    let unknown = "https://repo1.maven.org/maven2/com/example/a.jar";
    assert_eq!(
        candidate_urls(unknown, &mirror_config),
        vec![unknown.to_string()]
    );
}

#[test]
fn download_config_roundtrip_uses_camel_case() {
    let config = ClientDownloadConfig {
        provider: DownloadProviderKind::Bmclapi,
        fallback_to_official: false,
    };
    let raw = serde_json::to_string(&config).unwrap();
    assert!(raw.contains("\"provider\":\"bmclapi\""));
    assert!(raw.contains("\"fallbackToOfficial\":false"));
    let parsed: ClientDownloadConfig = serde_json::from_str(&raw).unwrap();
    assert_eq!(parsed, config);
}

#[test]
fn library_rules_follow_mojang_last_match_semantics() {
    let windows = HostEnv::windows_x64();
    assert!(library_allowed(None, &windows));

    let allow_windows = vec![super::plan::RuleDoc {
        action: "allow".to_string(),
        os: Some(super::plan::OsRuleDoc {
            name: Some("windows".to_string()),
            arch: None,
            version: None,
        }),
        features: None,
    }];
    assert!(library_allowed(Some(&allow_windows), &windows));

    let allow_osx = vec![super::plan::RuleDoc {
        action: "allow".to_string(),
        os: Some(super::plan::OsRuleDoc {
            name: Some("osx".to_string()),
            arch: None,
            version: None,
        }),
        features: None,
    }];
    assert!(!library_allowed(Some(&allow_osx), &windows));

    let allow_then_disallow_osx = vec![
        super::plan::RuleDoc {
            action: "allow".to_string(),
            os: None,
            features: None,
        },
        super::plan::RuleDoc {
            action: "disallow".to_string(),
            os: Some(super::plan::OsRuleDoc {
                name: Some("osx".to_string()),
                arch: None,
                version: None,
            }),
            features: None,
        },
    ];
    assert!(library_allowed(Some(&allow_then_disallow_osx), &windows));

    let feature_only = vec![super::plan::RuleDoc {
        action: "allow".to_string(),
        os: None,
        features: Some(serde_json::json!({ "is_demo_user": true })),
    }];
    assert!(!library_allowed(Some(&feature_only), &windows));
}

#[test]
fn maven_paths_and_version_ids_reject_traversal() {
    assert_eq!(
        maven_relative_path("com.mojang:brigadier:1.0.17").unwrap(),
        "com/mojang/brigadier/1.0.17/brigadier-1.0.17.jar"
    );
    assert_eq!(
        maven_relative_path("org.lwjgl:lwjgl:3.3.1:natives-windows").unwrap(),
        "org/lwjgl/lwjgl/3.3.1/lwjgl-3.3.1-natives-windows.jar"
    );
    assert_eq!(
        maven_relative_path("com.example:demo:1.0@zip").unwrap(),
        "com/example/demo/1.0/demo-1.0.zip"
    );
    assert!(maven_relative_path("com.example:..:1.0").is_err());

    assert!(validate_version_id("1.21.4").is_ok());
    assert!(validate_version_id("3D Shareware v1.34").is_ok());
    assert!(validate_version_id("../evil").is_err());
    assert!(validate_version_id("a/b").is_err());

    let root = temp_dir("paths");
    assert!(safe_join(&root, "com/example/demo.jar").is_ok());
    assert!(safe_join(&root, "../evil.jar").is_err());
    assert!(safe_join(&root, "/etc/passwd").is_err());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn plan_keeps_current_os_libraries_and_rewrites_asset_urls() {
    let version = parse_version_document(
        br#"{
            "id": "1.2.3",
            "assetIndex": {
                "id": "2",
                "sha1": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "size": 10,
                "url": "https://piston-meta.mojang.com/indexes/2.json"
            },
            "downloads": {
                "client": {
                    "sha1": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "size": 4,
                    "url": "https://piston-data.mojang.com/v1/objects/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/client.jar"
                }
            },
            "libraries": [
                {
                    "name": "com.example:demo:1.0",
                    "downloads": {
                        "artifact": {
                            "path": "com/example/demo/1.0/demo-1.0.jar",
                            "sha1": "cccccccccccccccccccccccccccccccccccccccc",
                            "size": 3,
                            "url": "https://libraries.minecraft.net/com/example/demo/1.0/demo-1.0.jar"
                        }
                    }
                },
                {
                    "name": "com.example:osxonly:1.0",
                    "rules": [{ "action": "allow", "os": { "name": "osx" } }],
                    "downloads": {
                        "artifact": {
                            "path": "../evil.jar",
                            "sha1": "dddddddddddddddddddddddddddddddddddddddd",
                            "size": 1,
                            "url": "https://libraries.minecraft.net/evil.jar"
                        }
                    }
                }
            ]
        }"#,
    )
    .unwrap();
    let assets = parse_asset_index(
        br#"{
            "objects": {
                "icons/a.txt": {
                    "hash": "eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee",
                    "size": 4
                }
            }
        }"#,
    )
    .unwrap();
    let root = temp_dir("plan");
    let mut config = ClientDownloadConfig::official();
    config.provider = DownloadProviderKind::Bmclapi;
    config.fallback_to_official = true;
    let plan = build_plan(
        &version,
        &assets,
        &root,
        &HostEnv::windows_x64(),
        &config,
        "https://resources.download.minecraft.net",
    )
    .unwrap();

    let labels: Vec<_> = plan.files.iter().map(|file| file.label.as_str()).collect();
    assert!(labels.iter().any(|label| label.contains("客户端")));
    assert!(labels.iter().any(|label| label.contains("demo")));
    assert!(labels.iter().any(|label| label.contains("icons/a.txt")));
    assert!(!labels.iter().any(|label| label.contains("osxonly")));
    assert!(plan
        .files
        .iter()
        .any(|file| { file.urls[0].starts_with("https://bmclapi2.bangbang93.com/assets/") }));
    assert!(plan
        .files
        .iter()
        .any(|file| file.urls[0].starts_with("https://bmclapi2.bangbang93.com/maven/")));
    let _ = fs::remove_dir_all(root);
}

#[test]
fn plan_rejects_library_path_traversal() {
    let version = parse_version_document(
        br#"{
            "id": "1.2.3",
            "assetIndex": {
                "id": "2",
                "sha1": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa",
                "size": 2,
                "url": "https://example.com/index.json"
            },
            "downloads": {
                "client": {
                    "sha1": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                    "size": 1,
                    "url": "https://example.com/client.jar"
                }
            },
            "libraries": [
                {
                    "name": "com.example:bad:1.0",
                    "downloads": {
                        "artifact": {
                            "path": "../evil.jar",
                            "sha1": "cccccccccccccccccccccccccccccccccccccccc",
                            "size": 1,
                            "url": "https://example.com/evil.jar"
                        }
                    }
                }
            ]
        }"#,
    )
    .unwrap();
    let assets = parse_asset_index(br#"{"objects":{}}"#).unwrap();
    let root = temp_dir("traversal");
    let err = build_plan(
        &version,
        &assets,
        &root,
        &HostEnv::windows_x64(),
        &ClientDownloadConfig::official(),
        "https://resources.download.minecraft.net",
    )
    .unwrap_err();
    assert!(err.contains("拒绝") || err.contains("不安全") || err.contains("路径"));
    assert!(!root.join("evil.jar").exists());
    let _ = fs::remove_dir_all(root);
}

#[test]
fn parses_version_manifest_and_keeps_sha1() {
    let raw = br#"{
        "latest": { "release": "1.21.4", "snapshot": "25w10a" },
        "versions": [
            {
                "id": "1.21.4",
                "type": "release",
                "url": "https://piston-meta.mojang.com/v1/packages/abc/1.21.4.json",
                "releaseTime": "2024-12-03T00:00:00+00:00",
                "sha1": "abc123"
            }
        ]
    }"#;
    let manifest = parse_manifest(raw).unwrap();
    assert_eq!(manifest.view.latest_release, "1.21.4");
    assert_eq!(manifest.view.versions[0].version_type, "release");
    assert_eq!(manifest.entries["1.21.4"].sha1, "abc123");
}

#[test]
fn persists_download_source_and_rejects_a_second_task() {
    let dir = temp_dir("config");
    let manager = ClientDownloadManager::with_client(dir.clone(), dir.clone(), test_http());
    let saved = manager
        .update_config(ClientDownloadConfig {
            provider: DownloadProviderKind::Bmclapi,
            fallback_to_official: false,
        })
        .unwrap();
    assert_eq!(saved.provider, DownloadProviderKind::Bmclapi);
    let reloaded = ClientDownloadManager::with_client(dir.clone(), dir.clone(), test_http());
    assert_eq!(
        reloaded.get_config().provider,
        DownloadProviderKind::Bmclapi
    );
    assert!(!reloaded.get_config().fallback_to_official);

    reloaded.reserve_task("task-a").unwrap();
    let registration = TaskRegistration::new(&reloaded.active, "task-a".to_string());
    let err = reloaded.reserve_task("task-b").unwrap_err();
    assert!(err.contains("已有客户端下载"));
    drop(registration);
    assert!(reloaded.reserve_task("task-c").is_ok());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn rejects_plaintext_downloads_outside_local_tests() {
    assert!(validate_download_url("https://example.com/client.jar", false).is_ok());
    assert!(validate_download_url("http://example.com/client.jar", false).is_err());
    assert!(validate_download_url("http://127.0.0.1:9/client.jar", true).is_ok());
    assert!(validate_download_url("http://127.0.0.1:9/client.jar", false).is_err());
}

#[tokio::test]
async fn falls_back_to_the_next_url_and_removes_corrupt_partials() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let good = b"client-bytes";
    let good_sha = sha1_hex(good);
    let mut routes = HashMap::new();
    routes.insert("/fail".to_string(), (500u16, b"nope".to_vec()));
    routes.insert("/good".to_string(), (200, good.to_vec()));
    routes.insert("/bad".to_string(), (200, b"corrupt".to_vec()));
    spawn_mock(listener, routes, Arc::new(Mutex::new(HashMap::new())));

    let dir = temp_dir("fallback");
    let dest = dir.join("client.jar");
    let client = test_http();
    let cancel = CancelToken::new();
    let credited = Arc::new(std::sync::atomic::AtomicI64::new(0));
    let credited_hook = credited.clone();
    let outcome = ensure_file(
        &client,
        &[format!("{base}/fail"), format!("{base}/good")],
        &dest,
        Some(&good_sha),
        &cancel,
        true,
        move |delta| {
            credited_hook.fetch_add(delta, std::sync::atomic::Ordering::SeqCst);
        },
    )
    .await
    .unwrap();
    assert!(matches!(
        outcome,
        super::fetch::FileFetchOutcome::Downloaded { bytes } if bytes == good.len() as u64
    ));
    assert_eq!(fs::read(&dest).unwrap(), good);

    let bad_dest = dir.join("bad.jar");
    let err = ensure_file(
        &client,
        &[format!("{base}/bad")],
        &bad_dest,
        Some(&good_sha),
        &CancelToken::new(),
        true,
        |_| {},
    )
    .await
    .unwrap_err();
    assert!(err.contains("SHA-1"));
    assert!(!bad_dest.exists());
    assert!(!dir.join("bad.jar.tmcl-part").exists());

    let cancel = CancelToken::new();
    cancel.cancel();
    let err = ensure_file(
        &client,
        &[format!("{base}/good")],
        &dir.join("cancelled.jar"),
        Some(&good_sha),
        &cancel,
        true,
        |_| {},
    )
    .await
    .unwrap_err();
    assert!(err.starts_with("已取消下载"));
    assert!(!dir.join("cancelled.jar").exists());
    let _ = fs::remove_dir_all(dir);
}

#[tokio::test]
async fn installs_client_libraries_and_assets_for_the_current_os() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let client_bytes = b"client-jar";
    let lib_bytes = b"library";
    let asset_bytes = b"icon";
    let client_sha = sha1_hex(client_bytes);
    let lib_sha = sha1_hex(lib_bytes);
    let asset_sha = sha1_hex(asset_bytes);
    let index = serde_json::json!({
        "virtual": true,
        "objects": {
            "icons/a.txt": { "hash": asset_sha, "size": asset_bytes.len() }
        }
    });
    let index_bytes = serde_json::to_vec(&index).unwrap();
    let index_sha = sha1_hex(&index_bytes);
    let version = serde_json::json!({
        "id": "1.0-test",
        "downloads": {
            "client": {
                "sha1": client_sha,
                "size": client_bytes.len(),
                "url": format!("{base}/client.jar")
            }
        },
        "assetIndex": {
            "id": "testassets",
            "sha1": index_sha,
            "size": index_bytes.len(),
            "url": format!("{base}/index.json")
        },
        "libraries": [
            {
                "name": "com.example:demo:1.0",
                "downloads": {
                    "artifact": {
                        "path": "com/example/demo/1.0/demo-1.0.jar",
                        "sha1": lib_sha,
                        "size": lib_bytes.len(),
                        "url": format!("{base}/demo.jar")
                    }
                }
            },
            {
                "name": "com.example:osxonly:1.0",
                "rules": [{ "action": "allow", "os": { "name": "osx" } }],
                "downloads": {
                    "artifact": {
                        "path": "com/example/osxonly/1.0/osxonly-1.0.jar",
                        "sha1": "0123456789abcdef0123456789abcdef01234567",
                        "size": 1,
                        "url": format!("{base}/osx.jar")
                    }
                }
            }
        ]
    });
    let version_bytes = serde_json::to_vec(&version).unwrap();
    let version_sha = sha1_hex(&version_bytes);

    let mut routes = HashMap::new();
    routes.insert("/version.json".to_string(), (200, version_bytes));
    routes.insert("/index.json".to_string(), (200, index_bytes));
    routes.insert("/client.jar".to_string(), (200, client_bytes.to_vec()));
    routes.insert("/demo.jar".to_string(), (200, lib_bytes.to_vec()));
    routes.insert("/osx.jar".to_string(), (500, b"no".to_vec()));
    routes.insert(
        format!("/assets/{}/{}", &asset_sha[..2], asset_sha),
        (200, asset_bytes.to_vec()),
    );
    let hits = Arc::new(Mutex::new(HashMap::new()));
    spawn_mock(listener, routes, hits.clone());

    let dir = temp_dir("install");
    let manager = ClientDownloadManager::with_client(dir.clone(), dir.clone(), test_http());
    let request = DirectInstall {
        version_id: "1.0-test".to_string(),
        version_url: format!("{base}/version.json"),
        version_sha1: version_sha,
        host: HostEnv::windows_x64(),
        asset_base: format!("{base}/assets"),
        allow_local_http: true,
        task_id: "install-1".to_string(),
    };
    let installed = manager
        .install_for_test(request.clone(), None)
        .await
        .unwrap();
    assert_eq!(installed.id, "1.0-test");
    assert_eq!(installed.source, "official");
    assert_eq!(
        fs::read(dir.join("versions/1.0-test/1.0-test.jar")).unwrap(),
        client_bytes
    );
    assert_eq!(
        fs::read(dir.join("libraries/com/example/demo/1.0/demo-1.0.jar")).unwrap(),
        lib_bytes
    );
    assert!(!dir
        .join("libraries/com/example/osxonly/1.0/osxonly-1.0.jar")
        .exists());
    assert_eq!(
        fs::read(dir.join(format!("assets/objects/{}/{}", &asset_sha[..2], asset_sha))).unwrap(),
        asset_bytes
    );
    assert_eq!(
        fs::read(dir.join("assets/virtual/testassets/icons/a.txt")).unwrap(),
        asset_bytes
    );
    assert_eq!(manager.list_installed().len(), 1);
    assert_eq!(
        hits.lock().unwrap().get("/osx.jar").copied().unwrap_or(0),
        0
    );

    hits.lock().unwrap().clear();
    let mut second = request;
    second.task_id = "install-2".to_string();
    manager.install_for_test(second, None).await.unwrap();
    let hits = hits.lock().unwrap().clone();
    assert_eq!(hits.get("/client.jar").copied().unwrap_or(0), 0);
    assert_eq!(hits.get("/demo.jar").copied().unwrap_or(0), 0);
    assert_eq!(hits.get("/version.json").copied().unwrap_or(0), 0);
    let _ = fs::remove_dir_all(dir);
}
