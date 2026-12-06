mod commands;
mod game_commands;
mod live;
mod migration;
mod models;
mod services;
mod skins;
mod studio;
mod window;

use services::core::Core;
use tauri::Manager;
use tauri_plugin_window_state::StateFlags;

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !game_commands::forward_quick_launch(app, args) {
                window::show_main(app)
            }
        }))
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(StateFlags::POSITION | StateFlags::SIZE | StateFlags::MAXIMIZED)
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            let data_dir = app.path().app_local_data_dir()?;
            app.manage(Core::new(data_dir.clone()));
            app.manage(services::accounts::MicrosoftAuth::default());
            app.manage(services::launch::Launcher::new());
            app.manage(services::discover::Discover::new(
                data_dir.join("discover"),
            )?);
            app.manage(services::update::Updates::default());
            app.manage(game_commands::GameActivity::default());
            app.manage(window::DesktopWindow::default());
            window::install_tray(app.handle())?;
            game_commands::prepare_startup(app.handle());
            Ok(())
        })
        .on_window_event(window::handle_event)
        .invoke_handler(tauri::generate_handler![
            commands::get_app_state,
            commands::save_settings,
            commands::complete_first_run,
            commands::reset_first_run,
            commands::save_profile,
            commands::select_profile,
            commands::delete_profile,
            commands::prepare_directories,
            commands::pick_directory,
            commands::get_hardware,
            commands::get_game_inventory,
            commands::discover_java,
            commands::pick_java,
            commands::open_game_directory,
            commands::app_version,
            live::pick_wallpaper,
            live::wallpaper_path,
            migration::migration_discover,
            migration::migration_pick,
            migration::migration_import,
            skins::skin_library,
            skins::skin_import,
            skins::skin_image,
            skins::skin_select,
            skins::skin_favorite,
            skins::skin_remove,
            studio::studio_list,
            studio::studio_read,
            studio::studio_apply,
            studio::studio_restore,
            services::accounts::microsoft_login,
            services::accounts::open_official_minecraft,
            services::accounts::cancel_microsoft_login,
            services::accounts::add_guest_account,
            services::accounts::select_account,
            services::accounts::remove_account,
            services::discover::discover_search,
            services::discover::discover_project,
            services::discover::discover_plan,
            services::discover::discover_install,
            services::discover::discover_library,
            services::discover::discover_favorite,
            services::discover::discover_cancel,
            services::discover::discover_import_pack,
            services::discover::discover_install_pack,
            services::discover::discover_export_pack,
            services::discover::discover_image,
            services::discover::discover_open_link,
            services::discover::discover_update_candidates,
            services::discover::discover_skip_update,
            services::discover::discover_transfers,
            game_commands::minecraft_versions,
            game_commands::minecraft_loader_versions,
            game_commands::install_minecraft,
            game_commands::minecraft_installation,
            game_commands::create_download_profile,
            game_commands::play_minecraft,
            game_commands::cancel_minecraft,
            game_commands::stop_minecraft,
            game_commands::install_java_runtime,
            game_commands::list_managed_java,
            game_commands::remove_managed_java,
            game_commands::archive_profile,
            game_commands::duplicate_profile,
            game_commands::export_profile,
            game_commands::import_profile,
            game_commands::doctor_report,
            game_commands::create_world_backup,
            game_commands::list_world_backups,
            game_commands::restore_world_backup,
            game_commands::create_profile_shortcut,
            game_commands::take_quick_launch,
            game_commands::open_launcher,
            services::update::update_overview,
            services::update::check_update,
            services::update::download_update,
            services::update::install_update,
            services::update::defer_update_install,
            services::update::install_deferred_update,
            services::update::open_releases,
            window::window_status,
            window::window_action,
        ])
        .run(tauri::generate_context!())
        .expect("failed to start eekrCraft");
}
