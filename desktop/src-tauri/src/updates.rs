//! App updates, checked and installed from Rust only.
//!
//! The update manifest URL and the minisign public keys are compiled in by
//! the release workflow (`AA_DESKTOP_UPDATE_URL`, `AA_DESKTOP_UPDATER_PUBKEY`,
//! and optionally `AA_DESKTOP_UPDATER_PUBKEY_NEXT` for key rotation). A build
//! without them, such as a local or CI build, has no updater.
//!
//! The app checks shortly after start and every six hours. It never installs
//! by itself: the shell shows the new version and its notes, and the user
//! clicks Install. The signature is checked against the current key, then
//! the next key. Downgrades are refused (the plugin's default).

use serde::Serialize;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Manager, Runtime};
use tauri_plugin_updater::{Update, UpdaterExt};
use url::Url;

const FIRST_CHECK: Duration = Duration::from_secs(30);
const CHECK_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
const NOTES_MAX: usize = 2000;

#[derive(Debug, Clone, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct UpdateView {
    pub current_version: String,
    /// This build can update itself (it has a manifest URL and a key).
    pub enabled: bool,
    pub available: Option<String>,
    pub notes: Option<String>,
    /// Seconds since the Unix epoch.
    pub checked_at: Option<u64>,
    pub error: Option<String>,
    pub installing: bool,
}

#[derive(Default)]
pub struct Updates {
    view: Mutex<UpdateView>,
    pending: Mutex<Option<Update>>,
}

struct BuildConfig {
    endpoint: Url,
    keys: Vec<&'static str>,
}

fn build_config() -> Option<BuildConfig> {
    let endpoint = Url::parse(option_env!("AA_DESKTOP_UPDATE_URL")?).ok()?;
    if endpoint.scheme() != "https" {
        return None;
    }
    let keys: Vec<&'static str> = [
        option_env!("AA_DESKTOP_UPDATER_PUBKEY"),
        option_env!("AA_DESKTOP_UPDATER_PUBKEY_NEXT"),
    ]
    .into_iter()
    .flatten()
    .filter(|key| !key.trim().is_empty())
    .collect();
    if keys.is_empty() {
        return None;
    }
    Some(BuildConfig { endpoint, keys })
}

pub fn init<R: Runtime>(app: &AppHandle<R>) {
    let updates = Updates::default();
    {
        let mut view = updates.view.lock().expect("updates");
        view.current_version = app.package_info().version.to_string();
        view.enabled = build_config().is_some();
    }
    app.manage(updates);
    if build_config().is_none() {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FIRST_CHECK).await;
        loop {
            check(&handle).await;
            tokio::time::sleep(CHECK_EVERY).await;
        }
    });
}

pub fn view<R: Runtime>(app: &AppHandle<R>) -> UpdateView {
    app.state::<Updates>().view.lock().expect("updates").clone()
}

fn updater<R: Runtime>(
    app: &AppHandle<R>,
    config: &BuildConfig,
    key: &str,
) -> Result<tauri_plugin_updater::Updater, tauri_plugin_updater::Error> {
    app.updater_builder()
        .pubkey(key)
        .endpoints(vec![config.endpoint.clone()])?
        .timeout(Duration::from_secs(30))
        .build()
}

/// Look for a newer version. Nothing is downloaded here.
pub async fn check<R: Runtime>(app: &AppHandle<R>) -> UpdateView {
    let state = app.state::<Updates>();
    let Some(config) = build_config() else {
        return view(app);
    };
    let result = match updater(app, &config, config.keys[0]) {
        Ok(updater) => updater.check().await,
        Err(error) => Err(error),
    };
    {
        let mut view = state.view.lock().expect("updates");
        view.checked_at = Some(chrono_now());
        match &result {
            Ok(Some(update)) => {
                view.available = Some(update.version.clone());
                view.notes = update.body.as_deref().map(plain_notes);
                view.error = None;
            }
            Ok(None) => {
                view.available = None;
                view.notes = None;
                view.error = None;
            }
            Err(_) => view.error = Some("could not check for updates".to_string()),
        }
    }
    *state.pending.lock().expect("updates") = result.ok().flatten();
    view(app)
}

/// Download, verify, and install the update the last check found, then
/// restart. The signature is tried against the current key, then the next.
pub async fn install<R: Runtime>(app: &AppHandle<R>) -> Result<(), String> {
    let state = app.state::<Updates>();
    let config = build_config().ok_or("this build does not update itself")?;
    let Some(found) = state.pending.lock().expect("updates").clone() else {
        return Err("there is no update to install".to_string());
    };
    state.view.lock().expect("updates").installing = true;
    let mut last_error = String::from("the update could not be installed");
    for key in &config.keys {
        // Re-check with this key so the plugin verifies against it.
        let update = match updater(app, &config, key) {
            Ok(updater) => match updater.check().await {
                Ok(Some(update)) if update.version == found.version => update,
                Ok(_) => {
                    last_error = "the update is no longer offered".to_string();
                    break;
                }
                Err(_) => continue,
            },
            Err(_) => continue,
        };
        match update.download_and_install(|_, _| {}, || {}).await {
            Ok(()) => {
                app.restart();
            }
            Err(tauri_plugin_updater::Error::Minisign(_)) => {
                last_error = "the update's signature did not match this app's keys".to_string();
                continue;
            }
            Err(_) => {
                last_error = "the update could not be downloaded or installed".to_string();
                break;
            }
        }
    }
    let mut view = state.view.lock().expect("updates");
    view.installing = false;
    view.error = Some(last_error.clone());
    Err(last_error)
}

/// Release notes are shown as plain text, shortened.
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

fn chrono_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0)
}
