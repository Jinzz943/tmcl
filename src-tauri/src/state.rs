use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex as StdMutex;
use tokio::sync::Mutex;

use crate::auth::AuthManager;
use crate::curseforge;
use crate::java_runtime::JavaRuntimeManager;
use crate::models::{CrateDependencyInfo, InstanceProfile, LauncherInfo, LauncherStats};

pub struct LauncherState {
    pub data_dir: PathBuf,
    pub minecraft_dir: PathBuf,
    pub http_client: reqwest::Client,
    pub modrinth: ferinth::Ferinth<()>,
    pub instances: Mutex<Vec<InstanceProfile>>,
    pub stats: StdMutex<LauncherStats>,
    pub java_manager: JavaRuntimeManager,
    pub auth_manager: AuthManager,
    pub curseforge_api_key: Mutex<Option<String>>,
}

impl LauncherState {
    pub fn initialize() -> Self {
        let data_dir = dirs::data_dir()
            .unwrap_or_else(|| PathBuf::from("."))
            .join("tmcl");
        let minecraft_dir = data_dir.join("minecraft");

        let _ = fs::create_dir_all(&data_dir);
        let _ = fs::create_dir_all(&minecraft_dir);

        let instances = load_instances(&data_dir);
        let stats = load_stats(&data_dir, &instances);

        let http_client = reqwest::Client::builder()
            .user_agent(concat!("TMCL/", env!("CARGO_PKG_VERSION")))
            .build()
            .unwrap_or_default();

        let java_manager = JavaRuntimeManager::new(data_dir.clone(), http_client.clone());
        let auth_manager = AuthManager::new(data_dir.clone(), http_client.clone());
        let curseforge_api_key = curseforge::load_api_key(&data_dir);

        Self {
            data_dir,
            minecraft_dir,
            http_client,
            modrinth: ferinth::Ferinth::default(),
            instances: Mutex::new(instances),
            stats: StdMutex::new(stats),
            java_manager,
            auth_manager,
            curseforge_api_key: Mutex::new(curseforge_api_key),
        }
    }

    pub fn total_playtime_seconds(&self) -> u64 {
        self.stats
            .lock()
            .map(|guard| guard.total_playtime_seconds)
            .unwrap_or(0)
    }

    pub fn add_playtime_seconds(&self, delta_seconds: u64) -> Result<u64, String> {
        let mut guard = self
            .stats
            .lock()
            .map_err(|_| "Failed to lock launcher stats".to_string())?;
        guard.total_playtime_seconds = guard.total_playtime_seconds.saturating_add(delta_seconds);
        let total = guard.total_playtime_seconds;
        let path = stats_file_path(&self.data_dir);
        let content = serde_json::to_string_pretty(&*guard).map_err(|e| e.to_string())?;
        fs::write(path, content).map_err(|e| e.to_string())?;
        Ok(total)
    }

    pub fn info(&self) -> LauncherInfo {
        LauncherInfo {
            name: "TMCL".to_string(),
            version: env!("CARGO_PKG_VERSION").to_string(),
            os: std::env::consts::OS.to_string(),
            arch: std::env::consts::ARCH.to_string(),
            data_dir: self.data_dir.to_string_lossy().to_string(),
            minecraft_dir: self.minecraft_dir.to_string_lossy().to_string(),
            total_playtime_seconds: self.total_playtime_seconds(),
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

fn stats_file_path(data_dir: &Path) -> PathBuf {
    data_dir.join("stats.json")
}

fn load_instances(data_dir: &Path) -> Vec<InstanceProfile> {
    let path = instances_file_path(data_dir);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn load_stats(data_dir: &Path, instances: &[InstanceProfile]) -> LauncherStats {
    let path = stats_file_path(data_dir);
    if let Ok(raw) = fs::read_to_string(path) {
        if let Ok(stats) = serde_json::from_str::<LauncherStats>(&raw) {
            return stats;
        }
    }
    let total_playtime_seconds = instances
        .iter()
        .fold(0u64, |acc, item| acc.saturating_add(item.playtime_seconds));
    LauncherStats {
        total_playtime_seconds,
    }
}
