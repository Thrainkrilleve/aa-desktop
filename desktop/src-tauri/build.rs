fn main() {
    // Commands are not granted to every window. The capability file names
    // the ones the main shell may call. There is no fs, shell, http, dialog,
    // or opener permission, and the autostart plugin's own commands are not
    // granted either; the shell reaches it through set_autostart. The same goes
    // for the updater plugin: only update_status/check/install exist here.
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "list_servers",
            "preview_server",
            "add_server",
            "rename_server",
            "remove_server",
            "select_server",
            "runtime_config",
            "set_allow_http_localhost",
            "session",
            "sign_in",
            "sign_out",
            "launcher",
            "open_link",
            "open_admin",
            "diagnostics",
            "modules",
            "pilotstats_view",
            "pilotstats_set_auto",
            "pilotstats_choose_folder",
            "pilotstats_default_folder",
            "pilotstats_set_include_older",
            "pilotstats_set_paused",
            "pilotstats_open_session",
            "pilotstats_call",
            "pilotstats_enable_read",
            "pilotstats_open_page",
            "pilotstats_resync",
            "autostart_enabled",
            "set_autostart",
            "update_status",
            "update_check",
            "update_install",
            "intel_snapshot",
            "intel_map",
            "intel_set_rules",
            "intel_choose_folder",
            "intel_test_alert",
            "intel_portrait",
        ]));
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
