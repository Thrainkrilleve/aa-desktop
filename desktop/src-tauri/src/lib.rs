//! Tauri shell. Network, tokens, and the keychain stay in `aa-desktop-core`.

#![forbid(unsafe_code)]

mod commands;

use aa_desktop_core::App;
use tauri::Manager;

pub fn run() {
    tauri::Builder::default()
        .setup(|app| {
            let directory = app
                .path()
                .app_config_dir()
                .map_err(|error| error.to_string())?;
            let core = App::load(&directory).map_err(|error| error.to_string())?;
            app.manage(core);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_servers,
            commands::preview_server,
            commands::add_server,
            commands::remove_server,
            commands::select_server,
            commands::runtime_config,
            commands::set_allow_http_localhost,
            commands::session,
            commands::sign_in,
            commands::sign_out,
            commands::launcher,
            commands::open_link,
            commands::diagnostics,
        ])
        .run(tauri::generate_context!())
        .expect("AA Desktop failed to start");
}
