//! Intel watcher thread. Log bytes stay in the core. This file only wakes
//! the scan, emits events, and shows an OS notification when a rule matches.

use aa_desktop_core::{
    default_log_root, portraits_data_url, Alert, AlertRules, AltView, IntelHealth, IntelHub, Map,
    MapChart, TickerRow,
};
use notify::Watcher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

pub struct IntelState {
    pub hub: Mutex<IntelHub>,
    portraits: PathBuf,
    settings: PathBuf,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IntelSnapshot {
    pub health: IntelHealth,
    pub alts: Vec<AltView>,
    pub ticker: Vec<TickerRow>,
    pub rules: AlertRules,
    pub folder: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct CmdError {
    pub message: String,
}

impl IntelState {
    pub fn load(config: &Path, data: &Path) -> Self {
        let settings = config.join("intel.json");
        let mut hub = IntelHub::new();
        if let Some(saved) = read_settings(&settings) {
            hub.set_folder(saved.folder.or_else(default_log_root));
            hub.set_rules(saved.rules);
        } else {
            hub.set_folder(default_log_root());
        }
        Self {
            hub: Mutex::new(hub),
            portraits: data.join("portraits"),
            settings,
        }
    }

    fn snapshot(&self) -> IntelSnapshot {
        let hub = self.hub.lock().expect("intel");
        IntelSnapshot {
            health: hub.health(),
            alts: hub.alts(),
            ticker: hub.ticker(),
            rules: hub.rules().clone(),
            folder: hub.folder().map(|path| path.display().to_string()),
        }
    }

    fn save(&self) {
        let hub = self.hub.lock().expect("intel");
        let saved = Saved {
            folder: hub.folder().map(|path| path.to_path_buf()),
            rules: hub.rules().clone(),
        };
        drop(hub);
        if let Ok(bytes) = serde_json::to_vec_pretty(&saved) {
            let _ = fs::write(&self.settings, bytes);
        }
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Saved {
    folder: Option<PathBuf>,
    rules: AlertRules,
}

fn read_settings(path: &Path) -> Option<Saved> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn spawn(app: AppHandle, state: Arc<IntelState>) {
    std::thread::spawn(move || {
        let (tx, rx) = mpsc::channel();
        let mut watcher = notify::recommended_watcher(move |event| {
            let _ = tx.send(event);
        })
        .ok();
        let mut watching: Option<PathBuf> = None;
        loop {
            if let Some(folder) = state
                .hub
                .lock()
                .expect("intel")
                .folder()
                .map(|p| p.to_path_buf())
            {
                if watching.as_ref() != Some(&folder) {
                    if let Some(previous) = watching.take() {
                        if let Some(watcher) = watcher.as_mut() {
                            let _ = watcher.unwatch(&previous);
                        }
                    }
                    if let Some(watcher) = watcher.as_mut() {
                        if watcher
                            .watch(&folder, notify::RecursiveMode::Recursive)
                            .is_ok()
                        {
                            watching = Some(folder);
                        }
                    }
                }
            }
            let alerts = state.hub.lock().expect("intel").scan();
            let snapshot = state.snapshot();
            let _ = app.emit("intel-health", &snapshot.health);
            let _ = app.emit("intel-alts", &snapshot.alts);
            let _ = app.emit("intel-ticker", &snapshot.ticker);
            for alert in alerts {
                let _ = app.emit("intel-alert", &alert);
                if alert.notify {
                    os_notify(&alert);
                }
            }
            let _ = rx.recv_timeout(Duration::from_millis(500));
        }
    });
}

fn os_notify(alert: &Alert) {
    let body = format!("{} · {}j · {}", alert.system, alert.jumps, alert.detail);
    let _ = notify_rust::Notification::new()
        .summary("AA Desktop intel")
        .body(&body)
        .show();
}

#[tauri::command]
pub fn intel_snapshot(state: State<'_, Arc<IntelState>>) -> IntelSnapshot {
    state.snapshot()
}

#[tauri::command]
pub fn intel_map() -> MapChart {
    Map::load().chart()
}

#[tauri::command]
pub fn intel_set_rules(state: State<'_, Arc<IntelState>>, rules: AlertRules) -> IntelSnapshot {
    {
        let mut hub = state.hub.lock().expect("intel");
        let mut rules = rules;
        if rules.max_jumps > 30 {
            rules.max_jumps = 30;
        }
        hub.set_rules(rules);
    }
    state.save();
    state.snapshot()
}

#[tauri::command]
pub async fn intel_choose_folder(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<IntelState>>,
) -> Result<IntelSnapshot, CmdError> {
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title("Choose your EVE logs folder")
        .set_parent(&window);
    if let Some(current) = state
        .hub
        .lock()
        .expect("intel")
        .folder()
        .map(|p| p.to_path_buf())
    {
        dialog = dialog.set_directory(current);
    }
    if let Some(folder) = dialog.pick_folder().await {
        state
            .hub
            .lock()
            .expect("intel")
            .set_folder(Some(folder.path().to_path_buf()));
        state.save();
    }
    Ok(state.snapshot())
}

/// Settings only. The map screen does not call this.
#[tauri::command]
pub fn intel_test_alert(app: AppHandle, state: State<'_, Arc<IntelState>>) -> Alert {
    let alert = state.hub.lock().expect("intel").test_alert();
    let _ = app.emit("intel-alert", &alert);
    if alert.notify {
        os_notify(&alert);
    }
    alert
}

#[tauri::command]
pub async fn intel_portrait(
    state: State<'_, Arc<IntelState>>,
    character_id: i64,
) -> Result<Option<String>, CmdError> {
    Ok(portraits_data_url(&state.portraits, character_id).await)
}
