use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use tokio::sync::Mutex;

use crate::auth::store::AccountStore;
use crate::java_runtime::JavaRuntimeManager;
use crate::models::{CrateDependencyInfo, InstanceProfile, LauncherInfo};

pub struct LauncherState {
    pub data_dir: PathBuf,
    pub minecraft_dir: PathBuf,
    pub http_client: reqwest::Client,
    pub modrinth: ferinth::Ferinth<()>,
    pub instances: Mutex<Vec<InstanceProfile>>,
    pub accounts: Mutex<AccountStore>,
    pub ms_login_cancel: Mutex<Option<Arc<AtomicBool>>>,
    pub java_manager: JavaRuntimeManager,
}

impl LauncherState {
    pub fn initialize() -> Self {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("tmcl");
        let minecraft_dir = data_dir.join("minecraft");

        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&minecraft_dir);

        // Initialize LightyLauncher global paths once per process.
        let _ = lighty_launcher::prelude::AppState::init("TMCL");

        let instances = load_instances(&data_dir);
        let accounts = AccountStore::load(&data_dir);

        let http_client = reqwest::Client::builder()
            .user_agent(concat!("TMCL/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        let java_manager = JavaRuntimeManager::new(data_dir.clone(), http_client.clone());

        Self {
            data_dir,
            minecraft_dir,
            http_client,
            modrinth: ferinth::Ferinth::default(),
            instances: Mutex::new(instances),
            accounts: Mutex::new(accounts),
            ms_login_cancel: Mutex::new(None),
            java_manager,
        }
    }

    pub fn info(&self) -> LauncherInfo {
        LauncherInfo {
            name: "TMCL".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            data_dir: self.data_dir.to_string_lossy().to_string(),
            minecraft_dir: self.minecraft_dir.to_string_lossy().to_string(),
            core_crates: vec![
                CrateDependencyInfo {
                    name: "lighty-launcher".to_string(),
                    version: "26.9.3".to_string(),
                    role: "Minecraft 启动核心、Mod Loader 安装、Java 运行时与认证引擎".to_string(),
                    repository: "https://github.com/Lighty-Launcher/LightyLauncherLib".to_string(),
                },
                CrateDependencyInfo {
                    name: "daedalus".to_string(),
                    version: "0.2.3".to_string(),
                    role: "Modrinth 官方 Minecraft 与 Mod Loader 元数据模型标准库".to_string(),
                    repository: "https://github.com/modrinth/daedalus".to_string(),
                },
                CrateDependencyInfo {
                    name: "ferinth".to_string(),
                    version: "2.13.1".to_string(),
                    role: "Modrinth API v2 权威 Rust 客户端（Mod / 整合包 / 光影）".to_string(),
                    repository: "https://github.com/gorilla-devs/ferinth".to_string(),
                },
                CrateDependencyInfo {
                    name: "furse".to_string(),
                    version: "1.6.1".to_string(),
                    role: "CurseForge REST API 权威 Rust 客户端".to_string(),
                    repository: "https://github.com/gorilla-devs/furse".to_string(),
                },
            ],
        }
    }

    pub fn save_instances_sync(&self, instances: &[InstanceProfile]) -> Result<(), String> {
        let path = instances_file_path(&self.data_dir);
        let content = serde_json::to_string_pretty(instances).map_err(|e| e.to_string())?;
        fs::write(path, content).map_err(|e| e.to_string())
    }
}

fn instances_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("instances.json")
}

fn load_instances(data_dir: &Path) -> Vec<InstanceProfile> {
    let path = instances_file_path(data_dir);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}
