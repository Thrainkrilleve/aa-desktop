//! Intel watcher thread. Log bytes stay in the core. This file only wakes
//! the scan, emits events, and shows an OS notification when a rule matches.

use aa_desktop_core::{
    acceptable_audio, audio_data_url, bundled_wav, chain_endpoint, chain_token, clamp_volume,
    clear_chain_token, default_log_root, dotlan_system_url, fetch_chains, fetch_sovereignty,
    fetch_system_jumps, fetch_system_kills, interpret_jumps, interpret_kills,
    interpret_sovereignty, layout_region, merge_bridges, mute_deadline, parse_bridges,
    plan_avoiding, portraits_data_url, remove_bridge, replace_esi_bridges, set_chain_token,
    silenced, tone_id, zkill_system_url, ActivityCache, ActivityView, Alert, AlertRules, AltView,
    AnsiblexBridge, App, IntelHealth, IntelHub, JumpCache, JumpCount, Map, MapChart, OsKeychain,
    RouteMode, RoutePlan, Schematic, SoundPrefs, SovCache, SovSystem, TickerRow, WormholeConfig,
    WormholeJump, CUSTOM,
};
use notify::Watcher;
use serde::{Deserialize, Serialize};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, State};

pub struct IntelState {
    pub hub: Mutex<IntelHub>,
    bridges: Mutex<Vec<AnsiblexBridge>>,
    wormhole: Mutex<WormholeConfig>,
    activity: Mutex<ActivityCache>,
    jumps: Mutex<JumpCache>,
    sovereignty: Mutex<SovCache>,
    portraits: PathBuf,
    settings: PathBuf,
    sound: Mutex<SoundPrefs>,
    sound_dir: PathBuf,
    close_to_tray: AtomicBool,
    close_hint_shown: AtomicBool,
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
        let mut bridges = Vec::new();
        let mut wormhole = WormholeConfig::default();
        let mut sound = SoundPrefs::default();
        let mut close_to_tray = false;
        let mut close_hint_shown = false;
        if let Some(saved) = read_settings(&settings) {
            hub.set_folder(saved.folder.or_else(default_log_root));
            hub.set_rules(saved.rules);
            bridges = saved.bridges;
            wormhole = saved.wormhole;
            sound = saved.sound;
            close_to_tray = saved.close_to_tray;
            close_hint_shown = saved.close_hint_shown;
        } else {
            hub.set_folder(default_log_root());
        }
        Self {
            hub: Mutex::new(hub),
            bridges: Mutex::new(bridges),
            wormhole: Mutex::new(wormhole),
            activity: Mutex::new(ActivityCache::new()),
            jumps: Mutex::new(JumpCache::new()),
            sovereignty: Mutex::new(SovCache::new()),
            portraits: data.join("portraits"),
            settings,
            sound: Mutex::new(sound),
            sound_dir: data.join("sounds"),
            close_to_tray: AtomicBool::new(close_to_tray),
            close_hint_shown: AtomicBool::new(close_hint_shown),
        }
    }

    pub fn close_to_tray(&self) -> bool {
        self.close_to_tray.load(Ordering::SeqCst)
    }

    pub fn set_close_to_tray(&self, enabled: bool) {
        self.close_to_tray.store(enabled, Ordering::SeqCst);
        self.save();
    }

    /// First time the window hides to the tray, the caller shows one notice.
    pub fn take_close_hint(&self) -> bool {
        if self.close_hint_shown.swap(true, Ordering::SeqCst) {
            return false;
        }
        self.save();
        true
    }

    pub fn sound_muted(&self) -> bool {
        self.sound
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .muted
    }

    pub fn set_muted(&self, muted: bool) {
        self.sound
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .muted = muted;
        self.save();
    }

    pub fn sound_prefs(&self) -> SoundPrefs {
        self.sound
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone()
    }

    pub(crate) fn hub(&self) -> MutexGuard<'_, IntelHub> {
        self.hub.lock().unwrap_or_else(|err| err.into_inner())
    }

    fn snapshot(&self) -> IntelSnapshot {
        let hub = self.hub();
        IntelSnapshot {
            health: hub.health(),
            alts: hub.alts(),
            ticker: hub.ticker(),
            rules: hub.rules().clone(),
            folder: hub.folder().map(|path| path.display().to_string()),
        }
    }

    fn save(&self) {
        let hub = self.hub();
        let folder = hub.folder().map(|path| path.to_path_buf());
        let rules = hub.rules().clone();
        drop(hub);
        let saved = Saved {
            folder,
            rules,
            bridges: self
                .bridges
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone(),
            wormhole: self
                .wormhole
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone(),
            sound: self
                .sound
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone(),
            close_to_tray: self.close_to_tray.load(Ordering::SeqCst),
            close_hint_shown: self.close_hint_shown.load(Ordering::SeqCst),
        };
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
    #[serde(default)]
    bridges: Vec<AnsiblexBridge>,
    #[serde(default)]
    wormhole: WormholeConfig,
    #[serde(default)]
    sound: SoundPrefs,
    #[serde(default)]
    close_to_tray: bool,
    #[serde(default)]
    close_hint_shown: bool,
}

#[tauri::command]
pub fn intel_set_close_to_tray(state: State<'_, Arc<IntelState>>, enabled: bool) -> bool {
    state.set_close_to_tray(enabled);
    enabled
}

#[tauri::command]
pub fn intel_close_to_tray(state: State<'_, Arc<IntelState>>) -> bool {
    state.close_to_tray()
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
            if crate::exit::is_quitting() {
                break;
            }
            if let Some(folder) = state.hub().folder().map(|path| path.to_path_buf()) {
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
            let alerts =
                catch_unwind(AssertUnwindSafe(|| state.hub().scan())).unwrap_or_else(|_| {
                    state.hub().note_fault();
                    Vec::new()
                });
            let snapshot = state.snapshot();
            let fingerprint = format!(
                "{}|{}|{}|{}|{}",
                snapshot.health.state,
                snapshot
                    .alts
                    .iter()
                    .map(|alt| {
                        format!(
                            "{}:{}:{}:{}:{}",
                            alt.name, alt.system_name, alt.active, alt.located, alt.online
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(","),
                snapshot
                    .ticker
                    .iter()
                    .map(|row| row.id)
                    .fold(0u64, |acc, id| acc.wrapping_add(id)),
                snapshot.ticker.len(),
                snapshot.rules.channels.len()
            );
            let mut last = last_intel();
            let changed = last.as_deref() != Some(fingerprint.as_str());
            if changed {
                *last = Some(fingerprint);
                let _ = app.emit("intel-health", &snapshot.health);
                let _ = app.emit("intel-alts", &snapshot.alts);
                let _ = app.emit("intel-ticker", &snapshot.ticker);
                let _ = app.emit("intel-rules", &snapshot.rules);
            }
            let prefs = state
                .sound
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .clone();
            let quiet = silenced(&prefs, unix_now());
            for mut alert in alerts {
                let kind = alert.tone.clone();
                alert.tone = tone_id(&kind, &prefs);
                if quiet {
                    alert.sound = false;
                    alert.notify = false;
                }
                let _ = app.emit("intel-alert", &alert);
                if alert.notify {
                    os_notify(&alert);
                }
            }
            let _ = rx.recv_timeout(Duration::from_millis(500));
            if crate::exit::is_quitting() {
                break;
            }
        }
    });
}

fn last_intel() -> std::sync::MutexGuard<'static, Option<String>> {
    static LAST: OnceLock<Mutex<Option<String>>> = OnceLock::new();
    LAST.get_or_init(|| Mutex::new(None))
        .lock()
        .unwrap_or_else(|err| err.into_inner())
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
        let mut hub = state.hub();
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
    if let Some(current) = state.hub().folder().map(|path| path.to_path_buf()) {
        dialog = dialog.set_directory(current);
    }
    if let Some(folder) = dialog.pick_folder().await {
        state.hub().set_folder(Some(folder.path().to_path_buf()));
        state.save();
    }
    Ok(state.snapshot())
}

/// Settings only. The map screen does not call this.
#[tauri::command]
pub fn intel_test_alert(app: AppHandle, state: State<'_, Arc<IntelState>>) -> Alert {
    let mut alert = state.hub().test_alert();
    let prefs = state
        .sound
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    alert.tone = tone_id("hostile", &prefs);
    if silenced(&prefs, unix_now()) {
        alert.sound = false;
        alert.notify = false;
    }
    let _ = app.emit("intel-alert", &alert);
    if alert.notify {
        os_notify(&alert);
    }
    alert
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundEdit {
    pub muted: Option<bool>,
    pub mute_minutes: Option<u16>,
    pub volume: Option<f32>,
    pub hostile: Option<String>,
    pub capital: Option<String>,
}

#[tauri::command]
pub fn intel_sound(
    app: AppHandle,
    state: State<'_, Arc<IntelState>>,
    edit: Option<SoundEdit>,
) -> SoundPrefs {
    if let Some(edit) = edit {
        {
            let mut prefs = state.sound.lock().unwrap_or_else(|err| err.into_inner());
            if let Some(muted) = edit.muted {
                prefs.muted = muted;
            }
            if let Some(minutes) = edit.mute_minutes {
                prefs.mute_until = if minutes == 0 {
                    None
                } else {
                    mute_deadline(unix_now(), minutes)
                };
            }
            if let Some(volume) = edit.volume {
                prefs.volume = clamp_volume(volume);
            }
            if let Some(hostile) = edit.hostile {
                let custom = prefs.custom;
                prefs.hostile = tone_id(
                    "hostile",
                    &SoundPrefs {
                        hostile,
                        custom,
                        ..SoundPrefs::default()
                    },
                );
            }
            if let Some(capital) = edit.capital {
                let custom = prefs.custom;
                prefs.capital = tone_id(
                    "capital",
                    &SoundPrefs {
                        capital,
                        custom,
                        ..SoundPrefs::default()
                    },
                );
            }
        }
        state.save();
        crate::tray::sync_muted(
            &app,
            state
                .sound
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .muted,
        );
    }
    state
        .sound
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

#[tauri::command]
pub async fn intel_pick_sound(
    window: tauri::WebviewWindow,
    state: State<'_, Arc<IntelState>>,
) -> Result<SoundPrefs, CmdError> {
    let dialog = rfd::AsyncFileDialog::new()
        .set_title("Choose an alert sound")
        .add_filter("Audio", &["wav", "mp3", "ogg"])
        .set_parent(&window);
    let Some(file) = dialog.pick_file().await else {
        return Ok(state
            .sound
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone());
    };
    let bytes = fs::read(file.path()).map_err(|_| CmdError {
        message: "that sound could not be read".into(),
    })?;
    let name = file.file_name();
    if !acceptable_audio(&name, &bytes) {
        return Err(CmdError {
            message: "choose a wav, mp3, or ogg under 1.5 MB".into(),
        });
    }
    let ext = std::path::Path::new(&name)
        .extension()
        .and_then(|ext| ext.to_str())
        .unwrap_or("wav");
    fs::create_dir_all(&state.sound_dir).map_err(|_| CmdError {
        message: "the sound folder could not be created".into(),
    })?;
    for entry in ["wav", "mp3", "ogg"] {
        let _ = fs::remove_file(state.sound_dir.join(format!("custom.{entry}")));
    }
    fs::write(state.sound_dir.join(format!("custom.{ext}")), &bytes).map_err(|_| CmdError {
        message: "the sound could not be stored".into(),
    })?;
    {
        let mut prefs = state.sound.lock().unwrap_or_else(|err| err.into_inner());
        prefs.custom = true;
    }
    state.save();
    Ok(state
        .sound
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone())
}

#[tauri::command]
pub fn intel_sound_clip(state: State<'_, Arc<IntelState>>, id: String) -> Result<String, CmdError> {
    let bytes = if id == CUSTOM {
        custom_bytes(&state.sound_dir).ok_or(CmdError {
            message: "no custom sound has been chosen".into(),
        })?
    } else {
        bundled_wav(&id).ok_or(CmdError {
            message: "that sound is not available".into(),
        })?
    };
    Ok(audio_data_url(&bytes))
}

fn custom_bytes(dir: &std::path::Path) -> Option<Vec<u8>> {
    for ext in ["wav", "mp3", "ogg"] {
        let path = dir.join(format!("custom.{ext}"));
        if let Ok(bytes) = fs::read(&path) {
            if acceptable_audio(&path.display().to_string(), &bytes) {
                return Some(bytes);
            }
        }
    }
    None
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[tauri::command]
pub async fn intel_portrait(
    state: State<'_, Arc<IntelState>>,
    character_id: i64,
) -> Result<Option<String>, CmdError> {
    Ok(portraits_data_url(&state.portraits, character_id).await)
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeEdit {
    pub paste: Option<String>,
    pub remove_from: Option<u32>,
    pub remove_to: Option<u32>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanRequest {
    pub origin: String,
    pub destination: String,
    pub mode: String,
    #[serde(default)]
    pub avoid: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WormholeEdit {
    pub enabled: Option<bool>,
    pub base_url: Option<String>,
    /// Empty clears the saved token. Missing leaves the saved token alone.
    pub token: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WormholeView {
    pub enabled: bool,
    pub base_url: String,
    pub has_token: bool,
    pub jumps: Vec<WormholeJump>,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AltJump {
    pub name: String,
    pub jumps: Option<u16>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemCard {
    pub id: u32,
    pub name: String,
    pub region: String,
    pub security: f32,
    pub alts: Vec<AltJump>,
    pub hits: Vec<TickerRow>,
    pub kills: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeSyncView {
    pub bridges: Vec<AnsiblexBridge>,
    pub error: Option<String>,
    pub scopes_needed: Vec<String>,
}

#[tauri::command]
pub async fn intel_sync_bridges(
    core: State<'_, Arc<App>>,
    state: State<'_, Arc<IntelState>>,
) -> Result<BridgeSyncView, CmdError> {
    let current = state
        .bridges
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    let report = match core.esi_jump_bridges().await {
        Ok(report) => report,
        Err(error) => {
            let message = error.to_string();
            let friendly = if message.contains("sign in") {
                "Sign in to an Alliance Auth server to sync jump bridges.".to_string()
            } else {
                message
            };
            return Ok(BridgeSyncView {
                bridges: current,
                error: Some(friendly),
                scopes_needed: Vec::new(),
            });
        }
    };
    if report.error.is_some() {
        return Ok(BridgeSyncView {
            bridges: current,
            error: report.error,
            scopes_needed: report.scopes_needed,
        });
    }
    let map = Map::load();
    let resolved: Vec<AnsiblexBridge> = report
        .bridges
        .iter()
        .filter_map(|(from, to)| {
            let from_system = map.get_name(from)?;
            let to_system = map.get_name(to)?;
            if from_system.id == to_system.id {
                return None;
            }
            Some(AnsiblexBridge::esi(
                from_system.id,
                to_system.id,
                from_system.name.clone(),
                to_system.name.clone(),
            ))
        })
        .collect();
    if !report.bridges.is_empty() && resolved.is_empty() {
        return Ok(BridgeSyncView {
            bridges: current,
            error: Some("The server named jump bridges this map does not know.".to_string()),
            scopes_needed: report.scopes_needed,
        });
    }
    let merged = replace_esi_bridges(&current, &resolved);
    *state.bridges.lock().unwrap_or_else(|err| err.into_inner()) = merged.clone();
    state.save();
    Ok(BridgeSyncView {
        bridges: merged,
        error: None,
        scopes_needed: report.scopes_needed,
    })
}

#[tauri::command]
pub fn intel_bridges(
    state: State<'_, Arc<IntelState>>,
    edit: Option<BridgeEdit>,
) -> Vec<AnsiblexBridge> {
    if let Some(edit) = edit {
        let mut bridges = state.bridges.lock().unwrap_or_else(|err| err.into_inner());
        if let Some(paste) = edit.paste {
            let added = parse_bridges(Map::load(), &paste);
            *bridges = merge_bridges(&bridges, &added);
        }
        if let (Some(from), Some(to)) = (edit.remove_from, edit.remove_to) {
            *bridges = remove_bridge(&bridges, from, to);
        }
        drop(bridges);
        state.save();
    }
    state
        .bridges
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone()
}

#[tauri::command]
pub fn intel_plan(state: State<'_, Arc<IntelState>>, request: PlanRequest) -> RoutePlan {
    let map = Map::load();
    let Some(origin) = map.get_name(request.origin.trim()) else {
        return RoutePlan {
            jumps: 0,
            hops: Vec::new(),
            error: Some("the origin system is not on the map".to_string()),
        };
    };
    let Some(destination) = map.get_name(request.destination.trim()) else {
        return RoutePlan {
            jumps: 0,
            hops: Vec::new(),
            error: Some("the destination system is not on the map".to_string()),
        };
    };
    let hostile = hostile_ids(&state);
    let bridges = state
        .bridges
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    let avoided: Vec<u32> = request
        .avoid
        .iter()
        .filter_map(|name| map.get_name(name.trim()).map(|system| system.id))
        .filter(|id| *id != origin.id && *id != destination.id)
        .collect();
    plan_avoiding(
        map,
        origin.id,
        destination.id,
        RouteMode::parse(&request.mode),
        &bridges,
        &hostile,
        &avoided,
    )
}

#[tauri::command]
pub fn intel_system(state: State<'_, Arc<IntelState>>, system_id: u32) -> Option<SystemCard> {
    let map = Map::load();
    let system = map.get_id(system_id)?;
    let hub = state.hub();
    let alts = hub
        .alts()
        .into_iter()
        .filter(|alt| alt.system_id.is_some())
        .map(|alt| AltJump {
            jumps: alt.system_id.and_then(|from| map.jumps(from, system.id)),
            name: alt.name,
        })
        .collect();
    let hits = hub
        .ticker()
        .into_iter()
        .filter(|row| row.system.eq_ignore_ascii_case(&system.name))
        .take(8)
        .collect();
    drop(hub);
    let kills = state
        .activity
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .view()
        .counts
        .into_iter()
        .find(|row| row.system_id == system.id)
        .map(|row| row.ships.saturating_add(row.pods))
        .unwrap_or(0);
    Some(SystemCard {
        id: system.id,
        name: system.name.clone(),
        region: system.region.clone(),
        security: system.security,
        alts,
        hits,
        kills,
    })
}

#[tauri::command]
pub async fn intel_activity(state: State<'_, Arc<IntelState>>) -> Result<ActivityView, CmdError> {
    let now = Instant::now();
    if state
        .activity
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .fresh(now)
    {
        return Ok(state
            .activity
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .view());
    }
    let previous = state
        .activity
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .view()
        .counts;
    let view = match fetch_system_kills().await {
        Ok(body) => interpret_kills(200, &body, &previous),
        Err(status) => interpret_kills(status, b"", &previous),
    };
    if view.error.is_none() {
        state
            .activity
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .store(view.counts.clone(), now);
    }
    Ok(view)
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayView {
    pub kills: Vec<aa_desktop_core::KillCount>,
    pub jumps: Vec<JumpCount>,
    pub sovereignty: Vec<SovSystem>,
    pub error: Option<String>,
}

#[tauri::command]
pub async fn intel_overlay(state: State<'_, Arc<IntelState>>) -> Result<OverlayView, CmdError> {
    let now = Instant::now();
    let kills = if state
        .activity
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .fresh(now)
    {
        state
            .activity
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .view()
            .counts
    } else {
        let previous = state
            .activity
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .view()
            .counts;
        let view = match fetch_system_kills().await {
            Ok(body) => interpret_kills(200, &body, &previous),
            Err(status) => interpret_kills(status, b"", &previous),
        };
        if view.error.is_none() {
            state
                .activity
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .store(view.counts.clone(), now);
        }
        view.counts
    };
    let (jumps, jump_error) = if state
        .jumps
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .fresh(now)
    {
        (
            state
                .jumps
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .rows(),
            None,
        )
    } else {
        let previous = state
            .jumps
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .rows();
        let (rows, error) = match fetch_system_jumps().await {
            Ok(body) => interpret_jumps(200, &body, &previous),
            Err(status) => interpret_jumps(status, b"", &previous),
        };
        if error.is_none() {
            state
                .jumps
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .store(rows.clone(), now);
        }
        (rows, error)
    };
    let (sovereignty, sov_error) = if state
        .sovereignty
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .fresh(now)
    {
        (
            state
                .sovereignty
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .rows(),
            None,
        )
    } else {
        let previous = state
            .sovereignty
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .rows();
        let (rows, error) = match fetch_sovereignty().await {
            Ok(body) => interpret_sovereignty(200, &body, &previous),
            Err(status) => interpret_sovereignty(status, b"", &previous),
        };
        if error.is_none() {
            state
                .sovereignty
                .lock()
                .unwrap_or_else(|err| err.into_inner())
                .store(rows.clone(), now);
        }
        (rows, error)
    };
    let error = jump_error.or(sov_error);
    Ok(OverlayView {
        kills,
        jumps,
        sovereignty,
        error,
    })
}

#[tauri::command]
pub fn intel_schematic(state: State<'_, Arc<IntelState>>, region: String) -> Schematic {
    let bridges = state
        .bridges
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .iter()
        .map(|bridge| (bridge.from_id, bridge.to_id))
        .collect::<Vec<_>>();
    layout_region(Map::load(), region.trim(), &bridges)
}

#[tauri::command]
pub fn intel_open_dotlan(system_id: u32) -> Result<(), CmdError> {
    let map = Map::load();
    let Some(system) = map.get_id(system_id) else {
        return Err(CmdError {
            message: "that system is not on the map".to_string(),
        });
    };
    let Some(url) = dotlan_system_url(&system.name) else {
        return Err(CmdError {
            message: "that system has no DOTLAN page".to_string(),
        });
    };
    open::that(url).map_err(|_| CmdError {
        message: "could not open the system browser".to_string(),
    })
}

#[tauri::command]
pub fn intel_open_zkill(system_id: u32) -> Result<(), CmdError> {
    let map = Map::load();
    if map.get_id(system_id).is_none() {
        return Err(CmdError {
            message: "that system is not on the map".to_string(),
        });
    }
    let url = zkill_system_url(system_id);
    open::that(&url).map_err(|_| CmdError {
        message: "could not open the system browser".to_string(),
    })
}

#[tauri::command]
pub async fn intel_wormholes(
    state: State<'_, Arc<IntelState>>,
    edit: Option<WormholeEdit>,
) -> Result<WormholeView, CmdError> {
    if let Some(edit) = edit {
        if let Some(base) = edit.base_url.as_deref() {
            if !base.trim().is_empty() {
                chain_endpoint(base).map_err(|error| CmdError {
                    message: error.to_string(),
                })?;
            }
        }
        if let Some(token) = edit.token.as_deref() {
            let store = OsKeychain;
            let result = if token.trim().is_empty() {
                clear_chain_token(&store)
            } else {
                set_chain_token(&store, token)
            };
            result.map_err(|error| CmdError {
                message: error.to_string(),
            })?;
        }
        {
            let mut config = state.wormhole.lock().unwrap_or_else(|err| err.into_inner());
            if let Some(enabled) = edit.enabled {
                config.enabled = enabled;
            }
            if let Some(base) = edit.base_url {
                config.base_url = base.trim().to_string();
            }
        }
        state.save();
    }
    let config = state
        .wormhole
        .lock()
        .unwrap_or_else(|err| err.into_inner())
        .clone();
    let has_token = chain_token(&OsKeychain).ok().flatten().is_some();
    if !config.enabled || config.base_url.trim().is_empty() {
        return Ok(WormholeView {
            enabled: config.enabled,
            base_url: config.base_url,
            has_token,
            jumps: Vec::new(),
            error: None,
        });
    }
    let url = match chain_endpoint(&config.base_url) {
        Ok(url) => url,
        Err(error) => {
            return Ok(WormholeView {
                enabled: config.enabled,
                base_url: config.base_url,
                has_token,
                jumps: Vec::new(),
                error: Some(error.to_string()),
            });
        }
    };
    let token = chain_token(&OsKeychain).ok().flatten();
    match fetch_chains(&url, token.as_deref()).await {
        Ok(jumps) => Ok(WormholeView {
            enabled: true,
            base_url: config.base_url,
            has_token,
            jumps,
            error: None,
        }),
        Err(error) => Ok(WormholeView {
            enabled: true,
            base_url: config.base_url,
            has_token,
            jumps: Vec::new(),
            error: Some(error.to_string()),
        }),
    }
}

fn hostile_ids(state: &IntelState) -> Vec<u32> {
    let map = Map::load();
    let hub = state.hub();
    hub.ticker()
        .into_iter()
        .filter(|row| !row.clear)
        .filter_map(|row| map.get_name(&row.system).map(|system| system.id))
        .collect()
}
