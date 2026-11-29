//! Signed app updates.
//!
//! The manifest URL and the minisign public key live in `tauri.conf.json`.
//! The public key starts empty so a local build compiles before a key exists.
//! Until a real key is pasted in, this module does not contact the update
//! server. A release build refuses to publish while that key is still empty.
//!
//! The signature check is the plugin's own minisign check. Nothing here
//! disables it, accepts an unsigned file, or allows an `http` endpoint.
//! The app never installs or restarts on its own: the shell shows the new
//! version, and the user clicks Update & Restart.

use base64::Engine;
use serde::Serialize;
use serde_json::Value;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::UpdaterExt;
use url::Url;

const ENDPOINT: &str =
    "https://github.com/Thrainkrilleve/aa-desktop/releases/latest/download/latest.json";
const FIRST_CHECK: Duration = Duration::from_secs(3);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const NOTES_MAX: usize = 2000;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub current_version: String,
    /// This build has a minisign public key, so it can update itself.
    pub enabled: bool,
    pub available: Option<String>,
    pub notes: Option<String>,
    /// Quiet result of the last check. Not an error dialog.
    pub status: Option<String>,
    /// Seconds since the Unix epoch.
    pub checked_at: Option<u64>,
    pub error: Option<String>,
    pub installing: bool,
    pub downloaded: u64,
    pub download_total: Option<u64>,
}

#[derive(Default)]
pub struct Updates {
    view: Mutex<UpdateView>,
}

pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let updates = Updates::default();
    {
        let mut view = updates.view.lock().expect("updates");
        view.current_version = app.package_info().version.to_string();
        view.enabled = signing_key().is_some();
    }
    app.manage(updates);
    if signing_key().is_none() {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            let _ = check(&handle, false).await;
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

pub fn view<R: Runtime>(app: &AppHandle<R>) -> UpdateView {
    let state = app.state::<Updates>();
    let mut view = state.view.lock().expect("updates");
    view.current_version = app.package_info().version.to_string();
    view.enabled = signing_key().is_some();
    view.clone()
}

/// `manual` is the Settings button. A background check that cannot reach the
/// server, or finds no release, stays quiet.
pub async fn check<R: Runtime>(app: &AppHandle<R>, manual: bool) -> UpdateView {
    let state = app.state::<Updates>();
    let Some(pubkey) = signing_key() else {
        if manual {
            set_status(app, "This build has no update signing key yet.");
        }
        return view(app);
    };
    let result = match updater(app, &pubkey) {
        Ok(updater) => updater.check().await,
        Err(_) => {
            if manual {
                set_status(app, "Could not check for updates.");
            }
            return view(app);
        }
    };
    {
        let mut view = state.view.lock().expect("updates");
        view.checked_at = Some(unix_now());
        view.error = None;
        view.installing = false;
        view.downloaded = 0;
        view.download_total = None;
        match result {
            Ok(Some(update)) => {
                view.available = Some(update.version);
                view.notes = update.body.as_deref().map(plain_notes);
                view.status = None;
            }
            Ok(None) => {
                view.available = None;
                view.notes = None;
                view.status = manual.then(|| "You're up to date.".to_string());
            }
            Err(_) => {
                if manual {
                    view.status = Some("Could not check for updates.".to_string());
                }
            }
        }
    }
    view(app)
}

/// Download, verify, install, then restart. The user asked for this.
pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let pubkey = signing_key().ok_or("this build has no update signing key yet")?;
    let mut keys = vec![pubkey];
    if let Some(next) = next_key() {
        if !keys.contains(&next) {
            keys.push(next);
        }
    }
    let mut last = "there is no update to install".to_string();
    for key in &keys {
        let updater = match updater(app, key) {
            Ok(updater) => updater,
            Err(_) => continue,
        };
        let update = match updater.check().await {
            Ok(Some(update)) => update,
            Ok(None) => {
                last = "there is no update to install".to_string();
                break;
            }
            Err(_) => {
                last = "could not check for updates".to_string();
                continue;
            }
        };
        {
            let state = app.state::<Updates>();
            let mut view = state.view.lock().expect("updates");
            view.installing = true;
            view.error = None;
            view.downloaded = 0;
            view.download_total = None;
            view.available = Some(update.version.clone());
        }
        let handle = app.clone();
        match update
            .download_and_install(
                move |chunk, total| {
                    let state = handle.state::<Updates>();
                    let mut view = state.view.lock().expect("updates");
                    view.downloaded = view.downloaded.saturating_add(chunk as u64);
                    view.download_total = total;
                },
                || {},
            )
            .await
        {
            Ok(()) => {
                // Windows relaunches from the installer. macOS and Linux use the
                // same restart the process plugin's command calls. That command
                // is not granted to the window.
                #[cfg(not(windows))]
                app.request_restart();
                return Ok(());
            }
            Err(tauri_plugin_updater::Error::Minisign(_)) => {
                last = "the update's signature did not match this app's key".to_string();
            }
            Err(_) => {
                last = "the update could not be downloaded or installed".to_string();
                break;
            }
        }
    }
    fail(app, &last)
}

fn fail<R: Runtime>(app: &AppHandle<R>, message: &str) -> Result<(), String> {
    let state = app.state::<Updates>();
    let mut view = state.view.lock().expect("updates");
    view.installing = false;
    view.error = Some(message.to_string());
    Err(message.to_string())
}

fn set_status<R: Runtime>(app: &AppHandle<R>, status: &str) {
    let state = app.state::<Updates>();
    let mut view = state.view.lock().expect("updates");
    view.status = Some(status.to_string());
    view.checked_at = Some(unix_now());
    view.error = None;
}

/// The updater from the compiled config: one https endpoint, one public key.
/// Signature verification stays on. `http` endpoints are refused.
fn updater<R: Runtime>(
    app: &AppHandle<R>,
    pubkey: &str,
) -> Result<tauri_plugin_updater::Updater, tauri_plugin_updater::Error> {
    let endpoint = Url::parse(ENDPOINT).expect("the update endpoint is a fixed https URL");
    if endpoint.scheme() != "https" {
        return Err(tauri_plugin_updater::Error::InsecureTransportProtocol);
    }
    app.updater_builder()
        .pubkey(pubkey)
        .endpoints(vec![endpoint])?
        .timeout(Duration::from_secs(30))
        .build()
}

/// Minisign public key. A release build gets it from
/// `AA_DESKTOP_UPDATER_PUBKEY` (set by `release.yml`). A local build uses
/// `plugins.updater.pubkey` in `tauri.conf.json` once that line is filled in.
/// Empty means updates stay off. The private key is never read here.
fn signing_key() -> Option<String> {
    let from_env = option_env!("AA_DESKTOP_UPDATER_PUBKEY").and_then(minisign_key);
    from_env.or_else(pubkey_from_config)
}

fn next_key() -> Option<String> {
    option_env!("AA_DESKTOP_UPDATER_PUBKEY_NEXT").and_then(minisign_key)
}

fn pubkey_from_config() -> Option<String> {
    let config: Value = serde_json::from_str(include_str!("../tauri.conf.json")).ok()?;
    config
        .pointer("/plugins/updater/pubkey")
        .and_then(Value::as_str)
        .and_then(minisign_key)
}

/// A Tauri updater public key.
///
/// `tauri signer generate` writes a `.pub` file that is the base64 encoding of
/// the minisign public key (`untrusted comment: minisign public key…` and a
/// line starting with `RW`). `plugins.updater.pubkey` must be that base64
/// string. A raw minisign key is accepted too and returned already encoded,
/// so the updater plugin can decode it.
fn minisign_key(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() || raw.contains("REPLACE") || raw.len() > 8192 {
        return None;
    }
    let compact: String = raw.split_whitespace().collect();
    if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&compact) {
        if let Ok(text) = std::str::from_utf8(&bytes) {
            if text.contains("untrusted comment") && has_key_line(text) {
                return Some(compact);
            }
        }
    }
    if has_key_line(raw) {
        return Some(base64::engine::general_purpose::STANDARD.encode(raw.as_bytes()));
    }
    None
}

fn has_key_line(text: &str) -> bool {
    text.lines().map(str::trim).any(|line| {
        line.len() >= 42
            && line.starts_with("RW")
            && line
                .bytes()
                .skip(2)
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'+' | b'/' | b'='))
    })
}

#[cfg(test)]
mod tests {
    use super::minisign_key;
    use base64::Engine;

    const RAW: &str = "untrusted comment: minisign public key: A49EF4746FA6E6D7\nRWTX5qZvdPSepDGWg2bz8n6ArQnBMwgQK1geVosorcbLzcunD+KJ+cYe\n";

    #[test]
    fn accepts_the_base64_pub_file_from_tauri_signer() {
        let encoded = base64::engine::general_purpose::STANDARD.encode(RAW.trim().as_bytes());
        assert!(encoded.starts_with("dW50cnVzdGVk"));
        assert_eq!(minisign_key(&encoded).as_deref(), Some(encoded.as_str()));
        assert_eq!(minisign_key(RAW).as_deref(), Some(encoded.as_str()));
    }

    #[test]
    fn rejects_a_string_that_is_not_a_public_key() {
        assert_eq!(minisign_key(""), None);
        assert_eq!(minisign_key("RW"), None);
        assert_eq!(minisign_key("not-a-key"), None);
    }
}

fn plain_notes(notes: &str) -> String {
    let cleaned: String = notes
        .chars()
        .filter(|ch| !ch.is_control() || *ch == '\n')
        .collect();
    if cleaned.chars().count() > NOTES_MAX {
        let mut short: String = cleaned.chars().take(NOTES_MAX).collect();
        short.push('…');
        short
    } else {
        cleaned
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
