use std::time::{SystemTime, UNIX_EPOCH};

use tauri::State;

use crate::launcher;
use crate::models::{
    CreateInstanceRequest, InstanceProfile, JavaRuntimeInfo, LauncherInfo,
    MinecraftVersionManifest, ModrinthProjectSummary,
};
use crate::state::LauncherState;

#[tauri::command]
pub fn get_launcher_info(state: State<'_, LauncherState>) -> LauncherInfo {
    state.info()
}

#[tauri::command]
pub async fn list_instances(state: State<'_, LauncherState>) -> Result<Vec<InstanceProfile>, String> {
    let guard = state.instances.lock().await;
    Ok(guard.clone())
}

#[tauri::command]
pub async fn create_instance(
    state: State<'_, LauncherState>,
    request: CreateInstanceRequest,
) -> Result<InstanceProfile, String> {
    let trimmed_name = request.name.trim();
    if trimmed_name.is_empty() {
        return Err("Instance name cannot be empty".to_string());
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    let safe_slug: String = trimmed_name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();

    let id = format!("{safe_slug}-{now}");
    let game_dir = state.minecraft_dir.join("instances").join(&id);
    std::fs::create_dir_all(&game_dir).map_err(|e| e.to_string())?;

    let profile = InstanceProfile {
        id,
        name: trimmed_name.to_string(),
        minecraft_version: request.minecraft_version,
        loader: request.loader,
        loader_version: request.loader_version.unwrap_or_default(),
        memory_mb: request.memory_mb.unwrap_or(4096),
        java_path: None,
        game_dir: game_dir.to_string_lossy().to_string(),
        created_at: now,
    };

    let mut guard = state.instances.lock().await;
    guard.push(profile.clone());
    state.save_instances_sync(&guard)?;
    Ok(profile)
}

#[tauri::command]
pub async fn delete_instance(
    state: State<'_, LauncherState>,
    instance_id: String,
) -> Result<(), String> {
    let mut guard = state.instances.lock().await;
    let before_len = guard.len();
    guard.retain(|item| item.id != instance_id);
    if guard.len() == before_len {
        return Err(format!("Instance '{instance_id}' not found"));
    }
    state.save_instances_sync(&guard)?;
    Ok(())
}

#[tauri::command]
pub async fn fetch_minecraft_versions(
    state: State<'_, LauncherState>,
) -> Result<MinecraftVersionManifest, String> {
    launcher::fetch_mojang_versions(&state.http_client).await
}

#[tauri::command]
pub fn detect_java_runtimes() -> Vec<JavaRuntimeInfo> {
    launcher::detect_java_runtimes()
}

#[tauri::command]
pub async fn get_modrinth_project(
    state: State<'_, LauncherState>,
    id_or_slug: String,
) -> Result<ModrinthProjectSummary, String> {
    launcher::fetch_modrinth_project(&state.modrinth, id_or_slug.trim()).await
}

#[tauri::command]
pub async fn launch_instance(
    state: State<'_, LauncherState>,
    instance_id: String,
    player_name: String,
) -> Result<String, String> {
    let trimmed_player = player_name.trim();
    if trimmed_player.is_empty() {
        return Err("Player name cannot be empty".to_string());
    }

    let profile = {
        let guard = state.instances.lock().await;
        guard
            .iter()
            .find(|item| item.id == instance_id)
            .cloned()
            .ok_or_else(|| format!("Instance '{instance_id}' not found"))?
    };

    launcher::launch_offline_instance(&profile, trimmed_player).await
}
