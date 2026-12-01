use std::fs;
use std::path::{Path, PathBuf};

use crate::auth::offline::generate_minecraft_offline_uuid;
use crate::auth::types::{
    now_unix_secs, AccountType, AccountsStoreData, AuthConfig, StoredAccount,
};

const ACCOUNTS_FILE: &str = "accounts.json";
const AUTH_CONFIG_FILE: &str = "auth_config.json";

pub fn accounts_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(ACCOUNTS_FILE)
}

pub fn auth_config_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join(AUTH_CONFIG_FILE)
}

pub fn load_accounts_store(data_dir: &Path) -> AccountsStoreData {
    let path = accounts_file_path(data_dir);
    if path.exists() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Ok(mut parsed) = serde_json::from_str::<AccountsStoreData>(&raw) {
                reconcile_active_account(&mut parsed);
                return parsed;
            }
        }
    }

    // 首次初始化时预置一个开箱即用的离线默认角色 Steve，避免新用户无账号可启动。
    let now = now_unix_secs();
    let default_uuid = generate_minecraft_offline_uuid("Steve");
    let default_id = format!("offline:{default_uuid}");
    let initial = AccountsStoreData {
        active_account_id: Some(default_id.clone()),
        accounts: vec![StoredAccount {
            id: default_id,
            account_type: AccountType::Offline,
            username: "Steve".to_string(),
            uuid: default_uuid,
            skin_url: None,
            skin_model: Some("classic".to_string()),
            cape_url: None,
            access_token: None,
            refresh_token: None,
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
            created_at: now,
            last_used_at: now,
            needs_reauth: false,
        }],
        yggdrasil_servers: Vec::new(),
    };
    let _ = save_accounts_store(data_dir, &initial);
    initial
}

pub fn save_accounts_store(data_dir: &Path, store: &AccountsStoreData) -> Result<(), String> {
    let path = accounts_file_path(data_dir);
    atomic_write_json(&path, store, true)
}

pub fn load_auth_config(data_dir: &Path) -> AuthConfig {
    let path = auth_config_file_path(data_dir);
    let mut cfg = fs::read_to_string(&path)
        .ok()
        .and_then(|raw| serde_json::from_str::<AuthConfig>(&raw).ok())
        .unwrap_or_default();

    if cfg.microsoft_client_id.trim().is_empty() {
        if let Ok(env_id) = std::env::var("TMCL_MSA_CLIENT_ID") {
            if !env_id.trim().is_empty() {
                cfg.microsoft_client_id = env_id.trim().to_string();
            }
        }
    }
    cfg
}

pub fn save_auth_config(data_dir: &Path, config: &AuthConfig) -> Result<(), String> {
    let path = auth_config_file_path(data_dir);
    atomic_write_json(&path, config, false)
}

pub fn reconcile_active_account(store: &mut AccountsStoreData) {
    let valid = store
        .active_account_id
        .as_ref()
        .is_some_and(|id| store.accounts.iter().any(|acc| &acc.id == id));
    if !valid {
        store.active_account_id = store.accounts.first().map(|acc| acc.id.clone());
    }
}

fn atomic_write_json<T: serde::Serialize>(
    path: &Path,
    value: &T,
    restrict_permissions: bool,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let content =
        serde_json::to_string_pretty(value).map_err(|e| format!("序列化账号数据失败：{e}"))?;
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, content).map_err(|e| format!("写入临时文件失败：{e}"))?;

    #[cfg(unix)]
    if restrict_permissions {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = restrict_permissions;

    // Windows 上 rename 覆盖已存在目标可能因文件锁失败，先尝试直接替换，失败则回退删后重命名。
    if fs::rename(&tmp_path, path).is_err() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        fs::rename(&tmp_path, path).map_err(|e| format!("保存账号文件失败：{e}"))?;
    }
    Ok(())
}
