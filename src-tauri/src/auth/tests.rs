use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use uuid::Uuid;

use crate::auth::injector::{ensure_authlib_injector_from_endpoints, inspect_local_injector};
use crate::auth::microsoft::{decode_xuid_from_jwt, MicrosoftEndpoints};
use crate::auth::offline::{
    generate_minecraft_offline_uuid, md5_digest, resolve_offline_uuid, validate_offline_username,
};
use crate::auth::types::{
    normalize_uuid, AccountType, AuthConfig, StoredAccount, YggdrasilLoginResult,
};
use crate::auth::yggdrasil::{normalize_initial_url, parse_textures_base64};
use crate::auth::AuthManager;

fn temp_test_dir(prefix: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("tmcl-auth-test-{prefix}-{}", Uuid::new_v4().simple()));
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

#[test]
fn test_md5_rfc1321_vectors() {
    assert_eq!(
        hex::encode(md5_digest(b"")),
        "d41d8cd98f00b204e9800998ecf8427e"
    );
    assert_eq!(
        hex::encode(md5_digest(b"abc")),
        "900150983cd24fb0d6963f7d28e17f72"
    );
    assert_eq!(
        hex::encode(md5_digest(b"message digest")),
        "f96b697d7cb7938d525a2f31aaf161d0"
    );
    assert_eq!(
        hex::encode(md5_digest(b"abcdefghijklmnopqrstuvwxyz")),
        "c3fcd3d76192e4007dfb496cca67e13b"
    );
}

#[test]
fn test_minecraft_offline_uuid_v3_matches_java_standard() {
    // 验证与 Java UUID.nameUUIDFromBytes("OfflinePlayer:<name>".getBytes(UTF_8)) 完全一致
    assert_eq!(
        generate_minecraft_offline_uuid("Steve"),
        "5627dd98-e6be-3c21-b8a8-e92344183641"
    );
    assert_eq!(
        generate_minecraft_offline_uuid("Notch"),
        "b50ad385-829d-3141-a216-7e7d7539ba7f"
    );
    assert_eq!(
        generate_minecraft_offline_uuid("Alex"),
        "36532b5e-c442-3dbb-a24c-c7e55d0f979a"
    );
}

#[test]
fn test_offline_username_and_uuid_validation() {
    assert_eq!(validate_offline_username("  Steve_1  ").unwrap(), "Steve_1");
    assert!(validate_offline_username("").is_err());
    assert!(validate_offline_username("ab").is_err());
    assert!(validate_offline_username("12345678901234567").is_err());
    assert!(validate_offline_username("bad name").is_err());
    assert!(validate_offline_username("玩家").is_err());

    let (auto_uuid, is_custom) = resolve_offline_uuid("Steve", None).unwrap();
    assert!(!is_custom);
    assert_eq!(auto_uuid, "5627dd98-e6be-3c21-b8a8-e92344183641");

    let (custom_uuid, is_custom) =
        resolve_offline_uuid("Steve", Some("0123456789ABCDEF0123456789abcdef")).unwrap();
    assert!(is_custom);
    assert_eq!(custom_uuid, "01234567-89ab-cdef-0123-456789abcdef");

    assert!(normalize_uuid("not-a-uuid").is_err());
}

#[test]
fn test_jwt_xuid_decoding_and_alg_check() {
    let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256","typ":"JWT"}"#);
    let payload = URL_SAFE_NO_PAD.encode(r#"{"xuid":"2535412345678901","sub":"abc"}"#);
    let token = format!("{header}.{payload}.sig");
    assert_eq!(
        decode_xuid_from_jwt(&token),
        Some("2535412345678901".to_string())
    );

    let legacy_payload = URL_SAFE_NO_PAD.encode(r#"{"xid":"99887766"}"#);
    let legacy_token = format!("{header}.{legacy_payload}.sig");
    assert_eq!(
        decode_xuid_from_jwt(&legacy_token),
        Some("99887766".to_string())
    );

    let bad_header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none"}"#);
    let bad_token = format!("{bad_header}.{payload}.");
    assert_eq!(decode_xuid_from_jwt(&bad_token), None);
}

#[test]
fn test_yggdrasil_url_normalization_and_textures_parsing() {
    let url = normalize_initial_url("littleskin.cn/api/yggdrasil").unwrap();
    assert_eq!(url.as_str(), "https://littleskin.cn/api/yggdrasil");

    let raw_textures = serde_json::json!({
        "textures": {
            "SKIN": {
                "url": "https://skin.example.com/textures/abc123",
                "metadata": { "model": "slim" }
            },
            "CAPE": {
                "url": "https://skin.example.com/textures/cape99"
            }
        }
    })
    .to_string();
    let encoded = STANDARD.encode(raw_textures.as_bytes());
    let parsed = parse_textures_base64(&encoded).expect("valid textures");
    assert_eq!(
        parsed.skin_url.as_deref(),
        Some("https://skin.example.com/textures/abc123")
    );
    assert_eq!(parsed.skin_model.as_deref(), Some("slim"));
    assert_eq!(
        parsed.cape_url.as_deref(),
        Some("https://skin.example.com/textures/cape99")
    );
}

#[test]
fn test_stored_account_debug_redacts_secrets() {
    let acc = StoredAccount {
        id: "msa:1".into(),
        account_type: AccountType::Microsoft,
        username: "Hero".into(),
        uuid: "01234567-89ab-cdef-0123-456789abcdef".into(),
        skin_url: None,
        skin_model: None,
        cape_url: None,
        access_token: Some("SUPER_SECRET_ACCESS_TOKEN".into()),
        refresh_token: Some("SUPER_SECRET_REFRESH_TOKEN".into()),
        client_token: None,
        expires_at: None,
        client_id: None,
        xuid: None,
        yggdrasil_server_url: None,
        yggdrasil_server_name: None,
        yggdrasil_homepage: None,
        yggdrasil_register: None,
        yggdrasil_login_account: None,
        yggdrasil_prefetched_metadata: None,
        custom_uuid: false,
        created_at: 0,
        last_used_at: 0,
        needs_reauth: false,
    };
    let debug_str = format!("{acc:?}");
    assert!(!debug_str.contains("SUPER_SECRET_ACCESS_TOKEN"));
    assert!(!debug_str.contains("SUPER_SECRET_REFRESH_TOKEN"));
    assert!(debug_str.contains("[REDACTED]"));
}

#[tokio::test]
async fn test_offline_account_lifecycle_and_persistence() {
    let dir = temp_test_dir("offline-crud");
    let client = reqwest::Client::new();
    let manager = AuthManager::new(dir.clone(), client.clone());

    let initial = manager.get_snapshot().await;
    assert_eq!(initial.accounts.len(), 1);
    assert_eq!(initial.accounts[0].username, "Steve");

    let added = manager
        .add_offline_account("Builder_01", None)
        .await
        .expect("add offline");
    assert_eq!(added.account_type, AccountType::Offline);
    assert_eq!(added.username, "Builder_01");
    assert!(added.is_active);
    assert_eq!(
        added.uuid,
        generate_minecraft_offline_uuid("Builder_01")
    );

    let updated = manager
        .update_offline_account(
            &added.id,
            "Architect",
            Some("11111111222233334444555566667777"),
        )
        .await
        .expect("update offline");
    assert_eq!(updated.username, "Architect");
    assert_eq!(updated.uuid, "11111111-2222-3333-4444-555566667777");
    assert!(updated.custom_uuid);

    let prepared = manager
        .prepare_for_launch(Some(&added.id))
        .await
        .expect("prepare offline launch");
    assert_eq!(prepared.user_profile.username, "Architect");
    assert_eq!(
        prepared.user_profile.uuid,
        "11111111-2222-3333-4444-555566667777"
    );
    assert!(prepared.jvm_options.is_empty());

    // 重新加载验证磁盘持久化
    let reloaded = AuthManager::new(dir.clone(), client);
    let snap = reloaded.get_snapshot().await;
    assert_eq!(snap.accounts.len(), 2);
    assert_eq!(snap.active_account_id.as_deref(), Some(added.id.as_str()));

    let after_remove = reloaded
        .remove_account(&added.id)
        .await
        .expect("remove offline");
    assert_eq!(after_remove.accounts.len(), 1);

    let _ = std::fs::remove_dir_all(dir);
}

// ============================================================================
// 本地 Mock HTTP 集成测试（验证完整微软登录链、Yggdrasil ALI/多角色/刷新与 Injector 校验）
// ============================================================================

struct MockResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

async fn start_mock_server<F>(handler: F) -> String
where
    F: Fn(String, String, String) -> MockResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind mock listener");
    let addr = listener.local_addr().expect("local addr");
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                break;
            };
            let h = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16384];
                let Ok(n) = socket.read(&mut buf).await else {
                    return;
                };
                if n == 0 {
                    return;
                }
                let req_str = String::from_utf8_lossy(&buf[..n]).to_string();
                let mut lines = req_str.split("\r\n");
                let request_line = lines.next().unwrap_or("");
                let mut parts = request_line.split_whitespace();
                let method = parts.next().unwrap_or("GET").to_string();
                let path = parts.next().unwrap_or("/").to_string();
                let body = req_str
                    .split_once("\r\n\r\n")
                    .map(|(_, b)| b.to_string())
                    .unwrap_or_default();

                let resp = h(method, path, body);
                let reason = match resp.status {
                    200 => "OK",
                    204 => "No Content",
                    400 => "Bad Request",
                    401 => "Unauthorized",
                    403 => "Forbidden",
                    404 => "Not Found",
                    _ => "Error",
                };
                let mut raw = format!(
                    "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp.status,
                    reason,
                    resp.body.len()
                );
                for (k, v) in resp.headers {
                    raw.push_str(&format!("{k}: {v}\r\n"));
                }
                raw.push_str("\r\n");
                let _ = socket.write_all(raw.as_bytes()).await;
                let _ = socket.write_all(&resp.body).await;
                let _ = socket.shutdown().await;
            });
        }
    });

    format!("http://{addr}")
}

#[tokio::test]
async fn test_microsoft_device_code_and_refresh_full_chain_mock() {
    let poll_calls = Arc::new(AtomicUsize::new(0));
    let poll_calls_srv = Arc::clone(&poll_calls);

    let jwt_header = URL_SAFE_NO_PAD.encode(r#"{"alg":"RS256"}"#);
    let jwt_payload = URL_SAFE_NO_PAD.encode(r#"{"xuid":"2535400001234567"}"#);
    let mc_jwt = format!("{jwt_header}.{jwt_payload}.mock_sig");
    let mc_jwt_clone = mc_jwt.clone();

    let base_url = start_mock_server(move |method, path, body| {
        match (method.as_str(), path.as_str()) {
            ("POST", "/oauth/devicecode") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "device_code": "dev-code-123",
                    "user_code": "ABCD-1234",
                    "verification_uri": "https://microsoft.com/devicelogin",
                    "expires_in": 300,
                    "interval": 1,
                    "message": "Please authorize"
                })
                .to_string()
                .into_bytes(),
            },
            ("POST", "/oauth/token") => {
                if body.contains("grant_type=refresh_token") {
                    return MockResponse {
                        status: 200,
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body: serde_json::json!({
                            "access_token": "ms-access-refreshed",
                            "refresh_token": "ms-refresh-rotated-2"
                        })
                        .to_string()
                        .into_bytes(),
                    };
                }
                let attempt = poll_calls_srv.fetch_add(1, Ordering::SeqCst);
                if attempt == 0 {
                    MockResponse {
                        status: 400,
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body: serde_json::json!({ "error": "authorization_pending" })
                            .to_string()
                            .into_bytes(),
                    }
                } else {
                    MockResponse {
                        status: 200,
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body: serde_json::json!({
                            "access_token": "ms-access-1",
                            "refresh_token": "ms-refresh-1"
                        })
                        .to_string()
                        .into_bytes(),
                    }
                }
            }
            ("POST", "/xbl") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "Token": "xbl-token-abc",
                    "DisplayClaims": { "xui": [{ "uhs": "uhs-999" }] }
                })
                .to_string()
                .into_bytes(),
            },
            ("POST", "/xsts") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "Token": "xsts-token-xyz",
                    "DisplayClaims": { "xui": [{ "uhs": "uhs-999" }] }
                })
                .to_string()
                .into_bytes(),
            },
            ("POST", "/mc/login") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "access_token": mc_jwt_clone,
                    "expires_in": 86400
                })
                .to_string()
                .into_bytes(),
            },
            ("GET", "/mc/profile") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "id": "8667ba71b85a4004af54457a9734eed7",
                    "name": "RealSteve",
                    "skins": [{
                        "state": "ACTIVE",
                        "url": "https://textures.minecraft.net/texture/mock_skin",
                        "variant": "SLIM"
                    }],
                    "capes": [{
                        "state": "ACTIVE",
                        "url": "https://textures.minecraft.net/texture/mock_cape"
                    }]
                })
                .to_string()
                .into_bytes(),
            },
            _ => MockResponse {
                status: 404,
                headers: vec![],
                body: b"not found".to_vec(),
            },
        }
    })
    .await;

    let endpoints = MicrosoftEndpoints {
        oauth_base: format!("{base_url}/oauth"),
        xbl_auth_url: format!("{base_url}/xbl"),
        xsts_auth_url: format!("{base_url}/xsts"),
        mc_login_url: format!("{base_url}/mc/login"),
        mc_profile_url: format!("{base_url}/mc/profile"),
    };

    let dir = temp_test_dir("msa-mock");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let manager = AuthManager::with_endpoints(dir.clone(), client, endpoints);
    manager
        .update_auth_config(AuthConfig {
            microsoft_client_id: "00000000-1111-2222-3333-444444444444".into(),
            authlib_injector_mirror_enabled: false,
        })
        .await
        .unwrap();

    let start = manager
        .start_microsoft_login(None)
        .await
        .expect("start device code");
    assert_eq!(start.user_code, "ABCD-1234");

    let account = manager
        .complete_microsoft_login(&start.flow_id, None)
        .await
        .expect("complete msa login");
    assert_eq!(account.account_type, AccountType::Microsoft);
    assert_eq!(account.username, "RealSteve");
    assert_eq!(account.uuid, "8667ba71-b85a-4004-af54-457a9734eed7");
    assert_eq!(account.xuid.as_deref(), Some("2535400001234567"));
    assert_eq!(
        account.skin_url.as_deref(),
        Some("https://textures.minecraft.net/texture/mock_skin")
    );
    assert_eq!(account.skin_model.as_deref(), Some("slim"));

    let refreshed = manager
        .refresh_account(&account.id)
        .await
        .expect("refresh msa account");
    assert_eq!(refreshed.username, "RealSteve");
    assert!(!refreshed.needs_reauth);

    let prepared = manager
        .prepare_for_launch(Some(&account.id))
        .await
        .expect("prepare msa launch");
    assert_eq!(prepared.user_profile.username, "RealSteve");
    assert_eq!(
        prepared.user_profile.xuid.as_deref(),
        Some("2535400001234567")
    );

    let _ = std::fs::remove_dir_all(dir);
}

#[tokio::test]
async fn test_yggdrasil_ali_multiprofile_and_injector_download_mock() {
    let jar_bytes = b"PK\x03\x04mock-authlib-injector-jar-payload".to_vec();
    let mut hasher = Sha256::new();
    hasher.update(&jar_bytes);
    let jar_sha256 = hex::encode(hasher.finalize());
    let jar_bytes_srv = jar_bytes.clone();
    let jar_sha256_srv = jar_sha256.clone();

    let textures_b64 = STANDARD.encode(
        serde_json::json!({
            "textures": {
                "SKIN": {
                    "url": "https://skin.mock/textures/char2.png",
                    "metadata": { "model": "classic" }
                }
            }
        })
        .to_string()
        .as_bytes(),
    );

    let meta_json = serde_json::json!({
        "meta": {
            "serverName": "MockSkin",
            "implementationName": "Blessing Skin Server",
            "implementationVersion": "6.0.0",
            "links": {
                "homepage": "https://skin.mock",
                "register": "https://skin.mock/auth/register"
            },
            "feature.non_email_login": true
        },
        "skinDomains": ["skin.mock"],
        "signaturePublickey": "-----BEGIN PUBLIC KEY-----\nMOCK\n-----END PUBLIC KEY-----\n"
    })
    .to_string();

    let meta_json_srv = meta_json.clone();
    let textures_b64_srv = textures_b64.clone();

    let base_url_holder: Arc<std::sync::Mutex<String>> = Arc::new(std::sync::Mutex::new(String::new()));
    let base_url_srv = Arc::clone(&base_url_holder);

    let base_url = start_mock_server(move |method, path, body| {
        let current_base = base_url_srv.lock().unwrap().clone();
        match (method.as_str(), path.as_str()) {
            // 网站首页返回 ALI 响应头，指示真正的 API 根路径在 /api/yggdrasil
            ("GET", "/") => MockResponse {
                status: 200,
                headers: vec![
                    ("Content-Type".into(), "text/html".into()),
                    ("X-Authlib-Injector-API-Location".into(), "/api/yggdrasil".into()),
                ],
                body: b"<html>Mock Skin Site</html>".to_vec(),
            },
            ("GET", "/api/yggdrasil") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: meta_json_srv.as_bytes().to_vec(),
            },
            ("POST", "/api/yggdrasil/authserver/authenticate") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "accessToken": "ygg-token-unbound",
                    "clientToken": "client-tok-1",
                    "availableProfiles": [
                        { "id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa", "name": "CharOne" },
                        { "id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "name": "CharTwo" }
                    ]
                })
                .to_string()
                .into_bytes(),
            },
            ("POST", "/api/yggdrasil/authserver/refresh") => {
                if body.contains("selectedProfile") {
                    MockResponse {
                        status: 200,
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body: serde_json::json!({
                            "accessToken": "ygg-token-bound",
                            "clientToken": "client-tok-1",
                            "selectedProfile": {
                                "id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                                "name": "CharTwo"
                            }
                        })
                        .to_string()
                        .into_bytes(),
                    }
                } else {
                    MockResponse {
                        status: 200,
                        headers: vec![("Content-Type".into(), "application/json".into())],
                        body: serde_json::json!({
                            "accessToken": "ygg-token-refreshed",
                            "clientToken": "client-tok-1",
                            "selectedProfile": {
                                "id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                                "name": "CharTwo"
                            }
                        })
                        .to_string()
                        .into_bytes(),
                    }
                }
            }
            ("POST", "/api/yggdrasil/authserver/validate") => MockResponse {
                status: 204,
                headers: vec![],
                body: vec![],
            },
            ("GET", "/api/yggdrasil/sessionserver/session/minecraft/profile/bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb") => {
                MockResponse {
                    status: 200,
                    headers: vec![("Content-Type".into(), "application/json".into())],
                    body: serde_json::json!({
                        "id": "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb",
                        "name": "CharTwo",
                        "properties": [{ "name": "textures", "value": textures_b64_srv }]
                    })
                    .to_string()
                    .into_bytes(),
                }
            }
            ("GET", "/injector/bad.json") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "build_number": 52,
                    "version": "1.2.5",
                    "download_url": format!("{current_base}/injector/good.jar"),
                    "checksums": {
                        "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
                    }
                })
                .to_string()
                .into_bytes(),
            },
            ("GET", "/injector/good.json") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: serde_json::json!({
                    "build_number": 53,
                    "version": "1.2.5",
                    "download_url": format!("{current_base}/injector/good.jar"),
                    "checksums": { "sha256": jar_sha256_srv }
                })
                .to_string()
                .into_bytes(),
            },
            ("GET", "/injector/good.jar") => MockResponse {
                status: 200,
                headers: vec![("Content-Type".into(), "application/java-archive".into())],
                body: jar_bytes_srv.clone(),
            },
            _ => MockResponse {
                status: 404,
                headers: vec![],
                body: b"not found".to_vec(),
            },
        }
    })
    .await;
    *base_url_holder.lock().unwrap() = base_url.clone();

    let dir = temp_test_dir("yggdrasil-mock");
    let client = reqwest::Client::builder().no_proxy().build().unwrap();
    let manager = AuthManager::new(dir.clone(), client.clone());

    // 1. 测试 authlib-injector 损坏校验和自动回退到正常源
    let bad_meta = format!("{base_url}/injector/bad.json");
    let good_meta = format!("{base_url}/injector/good.json");
    let inj_status = ensure_authlib_injector_from_endpoints(
        &client,
        &dir,
        &[(&bad_meta, false), (&good_meta, false)],
    )
    .await
    .expect("fallback injector download");
    assert!(inj_status.installed);
    assert!(inj_status.verified);
    assert_eq!(inj_status.version.as_deref(), Some("1.2.5"));
    assert_eq!(inspect_local_injector(&dir).sha256.as_deref(), Some(jar_sha256.as_str()));

    // 2. 测试通过首页 URL + ALI 自动发现皮肤站 API 根地址并触发多角色选择
    let login_res = manager
        .login_yggdrasil(&base_url, "player@skin.mock", "secret-pass")
        .await
        .expect("yggdrasil login");

    let (pending_id, profiles) = match login_res {
        YggdrasilLoginResult::SelectProfile {
            pending_session_id,
            server_name,
            api_root,
            profiles,
        } => {
            assert_eq!(server_name, "MockSkin");
            assert_eq!(api_root, format!("{base_url}/api/yggdrasil"));
            (pending_session_id, profiles)
        }
        other => panic!("expected SelectProfile, got {other:?}"),
    };
    assert_eq!(profiles.len(), 2);

    let chosen = manager
        .select_yggdrasil_profile(&pending_id, "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb")
        .await
        .expect("select char2");
    assert_eq!(chosen.account_type, AccountType::AuthlibInjector);
    assert_eq!(chosen.username, "CharTwo");
    assert_eq!(
        chosen.skin_url.as_deref(),
        Some("https://skin.mock/textures/char2.png")
    );
    assert_eq!(chosen.yggdrasil_server_name.as_deref(), Some("MockSkin"));

    // 3. 测试启动准备：必须生成 -javaagent 与 -Dauthlibinjector.yggdrasil.prefetched 参数以及 user_type=mojang
    let prepared = manager
        .prepare_for_launch(Some(&chosen.id))
        .await
        .expect("prepare yggdrasil launch");
    assert_eq!(prepared.user_type_override.as_deref(), Some("mojang"));

    let jvm_map: HashMap<String, String> = prepared.jvm_options.into_iter().collect();
    let expected_api = format!("{base_url}/api/yggdrasil");
    assert!(jvm_map
        .keys()
        .any(|k| k.starts_with("javaagent:") && k.ends_with(&format!("={expected_api}"))));
    assert_eq!(
        jvm_map.get("Dauthlibinjector.yggdrasil.prefetched"),
        Some(&STANDARD.encode(meta_json.as_bytes()))
    );
    assert_eq!(
        jvm_map.get("Dauthlibinjector.side").map(String::as_str),
        Some("client")
    );

    // 4. 测试令牌刷新
    let refreshed = manager
        .refresh_account(&chosen.id)
        .await
        .expect("refresh yggdrasil");
    assert_eq!(refreshed.username, "CharTwo");
    assert!(!refreshed.needs_reauth);

    let _ = std::fs::remove_dir_all(dir);
}
