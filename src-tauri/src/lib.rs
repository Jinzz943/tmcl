pub mod auth;
pub mod java_runtime;

mod commands;
mod curseforge;
mod launcher;
mod marketplace;
mod models;
mod state;

use state::LauncherState;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let launcher_state = LauncherState::initialize();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(launcher_state)
        .invoke_handler(tauri::generate_handler![
            commands::get_launcher_info,
            commands::list_instances,
            commands::create_instance,
            commands::delete_instance,
            commands::fetch_minecraft_versions,
            commands::detect_java_runtimes,
            commands::get_modrinth_project,
            commands::search_mod_marketplace,
            commands::import_marketplace_project,
            commands::curseforge_get_status,
            commands::curseforge_set_api_key,
            commands::curseforge_clear_api_key,
            commands::launch_instance,
            commands::auth_get_snapshot,
            commands::auth_get_config,
            commands::auth_update_config,
            commands::auth_add_offline_account,
            commands::auth_update_offline_account,
            commands::auth_set_active_account,
            commands::auth_remove_account,
            commands::auth_refresh_account,
            commands::auth_microsoft_start_device_code,
            commands::auth_microsoft_complete_login,
            commands::auth_microsoft_cancel_login,
            commands::auth_yggdrasil_probe_server,
            commands::auth_yggdrasil_remove_server,
            commands::auth_yggdrasil_login,
            commands::auth_yggdrasil_select_profile,
            commands::auth_get_injector_status,
            commands::auth_ensure_injector,
            commands::java_list_runtimes,
            commands::java_verify_runtime,
            commands::java_get_config,
            commands::java_update_config,
            commands::java_list_providers,
            commands::java_query_provider_builds,
            commands::java_install_runtime,
            commands::java_cancel_install,
            commands::java_uninstall_runtime,
            commands::java_add_manual_runtime,
            commands::java_remove_manual_runtime,
            commands::java_set_global_default,
            commands::java_set_instance_override,
            commands::java_match_minecraft_version,
            commands::java_resolve_for_instance,
            commands::java_example_mirror_rules,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TMCL Tauri application");
}
