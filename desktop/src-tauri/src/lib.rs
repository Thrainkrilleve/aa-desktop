//! Tauri shell. Network, tokens, the keychain, and the Gamelog folder stay in
//! `aa-desktop-core`.
//!
//! Closing the window quits unless the pilot chose "minimize to tray".
//! The tray's Quit always exits. A second launch focuses the running copy,
//! so two watchers never upload the same logs. Started by the OS at sign-in
//! ("start with Windows", off by default), the app opens in the tray only.

#![forbid(unsafe_code)]

mod clipboard;
mod commands;
mod debug_log;
mod exit;
mod hud;
mod intel;
mod scan;
mod tray;
mod updates;

use aa_desktop_core::{App, GamelogWatcher};
use std::sync::Arc;
use tauri::{Emitter, Manager, WindowEvent};

/// Passed by the OS autostart entry; the app then starts hidden in the tray.
pub const BACKGROUND_ARG: &str = "--background";

pub fn run() {
    tauri::Builder::default()
        // Must be registered first, so a second copy exits before it does
        // anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            tray::show_main(app);
        }))
        // Updates are checked and installed from Rust (updates.rs). The updater
        // and process plugins' own commands are not granted to the window.
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec![BACKGROUND_ARG]),
        ))
        .setup(|app| {
            let config = app
                .path()
                .app_config_dir()
                .map_err(|error| error.to_string())?;
            let log_dir = app
                .path()
                .app_log_dir()
                .unwrap_or_else(|_| config.join("logs"));
            debug_log::init(&log_dir, &config);
            let data = app
                .path()
                .app_data_dir()
                .map_err(|error| error.to_string())?;
            let core = Arc::new(App::load(&config).map_err(|error| error.to_string())?);
            let watcher = GamelogWatcher::new(Arc::clone(&core), &data);
            app.manage(Arc::clone(&core));
            app.manage(Arc::clone(&watcher));
            let intel_state = Arc::new(intel::IntelState::load(&config, &data));
            app.manage(Arc::clone(&intel_state));
            intel::spawn(app.handle().clone(), Arc::clone(&intel_state));
            app.manage(hud::StateConfig(config.clone()));
            let restoring = Arc::clone(&core);
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move {
                // The window can ask for the session before the network is
                // ready. Try again a little later and tell the UI each time,
                // so a saved refresh token does not look like a signed-out account.
                for delay in [0_u64, 2, 6] {
                    if delay > 0 {
                        tokio::time::sleep(std::time::Duration::from_secs(delay)).await;
                    }
                    restoring.resume_saved().await;
                    if let Ok(view) = restoring.session().await {
                        // Emit every pass. The first event can land before the
                        // page is listening, and a signed-in session must not
                        // be the last thing the window never hears.
                        let _ = handle.emit("auth-session", &view);
                    }
                }
            });
            tauri::async_runtime::spawn(watcher.run());
            tray::build(app.handle())?;
            updates::init(app.handle());
            if std::env::args().any(|arg| arg == BACKGROUND_ARG) {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                let app = window.app_handle();
                if window.label() == "hud" {
                    return;
                }
                let to_tray = app
                    .try_state::<std::sync::Arc<intel::IntelState>>()
                    .map(|state| state.close_to_tray())
                    .unwrap_or(false);
                if exit::close_should_quit(to_tray, exit::is_quitting()) {
                    exit::request_quit(&app);
                    return;
                }
                api.prevent_close();
                hud::close_hud(&app);
                let _ = window.hide();
                let show_hint = app
                    .try_state::<std::sync::Arc<intel::IntelState>>()
                    .map(|state| state.take_close_hint())
                    .unwrap_or(false);
                if show_hint {
                    let _ = notify_rust::Notification::new()
                        .summary("AA Desktop is still running")
                        .body("The window is in the tray. Quit is in the tray menu.")
                        .show();
                }
            }
            if let WindowEvent::Moved(position) = event {
                if window.label() == "hud" {
                    if let Ok(dir) = window.app_handle().path().app_config_dir() {
                        hud::remember_position(&dir, position.x as f64, position.y as f64);
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::list_servers,
            commands::preview_server,
            commands::add_server,
            commands::rename_server,
            commands::remove_server,
            commands::select_server,
            commands::runtime_config,
            commands::set_allow_http_localhost,
            commands::session,
            commands::sign_in,
            commands::sign_out,
            commands::launcher,
            commands::open_link,
            commands::open_admin,
            commands::diagnostics,
            commands::modules,
            commands::pilotstats_view,
            commands::pilotstats_set_auto,
            commands::pilotstats_choose_folder,
            commands::pilotstats_default_folder,
            commands::pilotstats_set_include_older,
            commands::pilotstats_set_paused,
            commands::pilotstats_open_session,
            commands::pilotstats_call,
            commands::pilotstats_enable_read,
            commands::pilotstats_open_page,
            commands::pilotstats_resync,
            commands::autostart_enabled,
            commands::set_autostart,
            commands::update_status,
            commands::update_check,
            commands::update_install,
            intel::intel_snapshot,
            intel::intel_map,
            intel::intel_set_rules,
            intel::intel_choose_folder,
            intel::intel_test_alert,
            intel::intel_sound,
            intel::intel_pick_sound,
            intel::intel_sound_clip,
            intel::intel_close_to_tray,
            intel::intel_set_close_to_tray,
            intel::intel_portrait,
            intel::intel_bridges,
            intel::intel_sync_bridges,
            intel::intel_plan,
            intel::intel_system,
            intel::intel_activity,
            intel::intel_overlay,
            intel::intel_schematic,
            intel::intel_open_zkill,
            intel::intel_open_dotlan,
            intel::intel_wormholes,
            scan::scan_parse,
            scan::scan_read_clipboard,
            scan::scan_watch,
            scan::scan_resolve,
            scan::scan_open,
            hud::hud_set_open,
            hud::hud_focus_main,
            hud::hud_dismiss,
            hud::hud_publish,
            debug_log::debug_settings,
            debug_log::debug_set,
            debug_log::debug_log,
            debug_log::debug_tail,
            debug_log::debug_open_logs,
            debug_log::debug_copy,
            debug_log::debug_export,
            debug_log::debug_test,
        ])
        .run(tauri::generate_context!())
        .expect("AA Desktop failed to start");
}
