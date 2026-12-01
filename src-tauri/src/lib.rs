mod auth;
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running TMCL Tauri application");
}
