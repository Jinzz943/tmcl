mod auth;
pub mod java_runtime;
mod commands;
mod launcher;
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
            commands::list_accounts,
            commands::set_active_account,
            commands::remove_account,
            commands::preview_offline_uuid,
            commands::create_offline_account,
            commands::start_microsoft_device_login,
            commands::complete_microsoft_device_login,
            commands::cancel_microsoft_device_login,
            commands::refresh_account,
            commands::discover_yggdrasil_server,
            commands::login_yggdrasil_account,
            commands::select_yggdrasil_profile,
            commands::ensure_authlib_injector,
            commands::launch_instance,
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
