//! The shell config is checked from the core tests so a webview is not required.

use std::path::Path;

#[test]
fn shell_csp_and_capabilities_stay_minimal() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../src-tauri");
    let config = std::fs::read_to_string(root.join("tauri.conf.json")).unwrap();
    let lowered = config.to_ascii_lowercase();
    assert!(!lowered.contains("unsafe-inline"));
    assert!(!lowered.contains("unsafe-eval"));
    assert!(lowered.contains("default-src 'none'"));
    assert!(!lowered.contains("\"fs"));
    assert!(!lowered.contains("$home"));
    assert!(!lowered.contains("**"));

    let capabilities = std::fs::read_to_string(root.join("capabilities/main.json")).unwrap();
    let caps = capabilities.to_ascii_lowercase();
    for forbidden in [
        "fs:",
        "shell:",
        "http:",
        "opener:",
        "dialog:",
        "autostart:",
        "single-instance:",
        "updater:",
        "process:",
        "$home",
        "**",
        "core:default",
    ] {
        assert!(!caps.contains(forbidden), "{forbidden} is granted");
        for entry in std::fs::read_dir(root.join("capabilities")).unwrap() {
            let text = std::fs::read_to_string(entry.unwrap().path())
                .unwrap()
                .to_ascii_lowercase();
            assert!(
                !text.contains(forbidden),
                "{forbidden} is granted in a capability"
            );
        }
    }
    assert!(caps.contains("allow-sign-in"));
    assert!(config.contains(
        "https://github.com/Thrainkrilleve/aa-desktop/releases/latest/download/latest.json"
    ));
    assert!(lowered.contains("\"createupdaterartifacts\": true"));
    assert!(!lowered.contains("dangerousinsecuretransportprotocol"));
    assert!(!lowered.contains("dangerousacceptinvalidcerts"));
    assert!(!lowered.contains("dangerousacceptinvalidhostnames"));
    assert!(caps.contains("\"windows\": [\"main\"]") || caps.contains("\"windows\":[\"main\"]"));

    let cargo = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!cargo.contains("tauri-plugin-fs"));
    assert!(!cargo.contains("tauri-plugin-shell"));
    assert!(!cargo.contains("tauri-plugin-http"));
    assert!(!cargo.contains("tauri-plugin-opener"));
    // The folder picker runs from Rust (rfd); no dialog plugin for the webview.
    assert!(!cargo.contains("tauri-plugin-dialog"));
}
