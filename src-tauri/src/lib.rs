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
            commands::launch_instance,
        ])
        .run(tauri::generate_context!())
        .expect("error while running TMCL Tauri application");
}
