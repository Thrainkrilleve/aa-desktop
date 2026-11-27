fn main() {
    // Commands are not granted to every window. The capability file names
    // the ones the main shell may call. There is no fs, shell, http, or
    // opener permission.
    let attributes =
        tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(&[
            "list_servers",
            "preview_server",
            "add_server",
            "remove_server",
            "select_server",
            "runtime_config",
            "set_allow_http_localhost",
            "session",
            "sign_in",
            "sign_out",
            "launcher",
            "open_link",
            "diagnostics",
        ]));
    tauri_build::try_build(attributes).expect("failed to run tauri-build");
}
