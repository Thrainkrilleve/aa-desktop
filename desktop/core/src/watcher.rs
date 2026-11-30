//! Automatic Gamelog upload to Pilot Stats.
//!
//! Every [`SCAN_INTERVAL`] (or when woken), for each server where the user
//! turned automatic upload on, the watcher lists the Gamelogs folder, picks
//! new or grown logs of the user's own characters, and sends them one at a
//! time through [`App::module_request`] to the `pilotstats` module. The token
//! stays in the core; the folder is read here and nowhere else.
//!
//! It stops a scan, and says why in the status, on: 429 (waits for
//! `Retry-After`), a missing scope (the user approves again), a missing
//! permission, a signed-out server, or the module being turned off.

use crate::gamelog::{
    self, AfterHeader, Decision, FileRecord, RecentResult, ServerLogs, WatchSettings,
};
use crate::modules::{self, ModuleBody, ModuleError, ModuleMethod};
use crate::{App, CoreError};
use chrono::{DateTime, Duration, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use uuid::Uuid;

/// Owner's choice: one scan a minute, matching the web scanner.
pub const SCAN_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);
pub const MODULE_ID: &str = "pilotstats";
/// Re-fetch the user's character list this often (or after `not_owned`).
const CHARACTERS_MAX_AGE_MINUTES: i64 = 10;
/// Uploads per scan at most; the rest go on the next scan.
const MAX_UPLOADS_PER_SCAN: usize = 25;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum WatchState {
    Off,
    Paused,
    Watching,
    Throttled,
    NeedsConsent,
    Forbidden,
    SignedOut,
    ModuleOff,
    FolderMissing,
    Error,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchStatus {
    pub state: WatchState,
    pub message: Option<String>,
    pub last_scan: Option<DateTime<Utc>>,
    pub retry_at: Option<DateTime<Utc>>,
    /// Uploads sent in the last scan.
    pub sent: usize,
    /// `parse_version` from the last character-list response.
    pub parse_version: Option<u32>,
    /// Logs still on disk that were uploaded under an older parser.
    pub parser_behind: usize,
}

impl WatchStatus {
    fn new(state: WatchState) -> Self {
        Self {
            state,
            message: None,
            last_scan: None,
            retry_at: None,
            sent: 0,
            parse_version: None,
            parser_behind: 0,
        }
    }

    fn with_message(state: WatchState, message: impl Into<String>) -> Self {
        Self {
            message: Some(message.into()),
            ..Self::new(state)
        }
    }
}

/// What the panel shows for one server.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchView {
    pub enabled: bool,
    pub include_older: bool,
    /// The folder in use, for display.
    pub folder: Option<String>,
    pub folder_is_default: bool,
    pub paused: bool,
    pub status: WatchStatus,
    pub recent: Vec<RecentResult>,
}

#[derive(Default)]
struct Inner {
    settings: BTreeMap<Uuid, WatchSettings>,
    state: BTreeMap<Uuid, ServerLogs>,
    status: HashMap<Uuid, WatchStatus>,
    characters: HashMap<Uuid, (HashSet<String>, DateTime<Utc>)>,
    /// One forced scan, including when automatic upload is off.
    resync: HashSet<Uuid>,
    throttled_until: HashMap<Uuid, DateTime<Utc>>,
    paused: bool,
}

pub struct GamelogWatcher {
    app: Arc<App>,
    directory: PathBuf,
    inner: Mutex<Inner>,
    wake: tokio::sync::Notify,
    scanning: tokio::sync::Mutex<()>,
    default_folder: Option<PathBuf>,
    stop: AtomicBool,
}

impl GamelogWatcher {
    /// `directory` is the app data directory (`watcher.json`,
    /// `gamelogs.json`).
    pub fn new(app: Arc<App>, directory: &Path) -> Arc<Self> {
        Self::with_default_folder(app, directory, gamelog::default_folder())
    }

    pub fn with_default_folder(
        app: Arc<App>,
        directory: &Path,
        default_folder: Option<PathBuf>,
    ) -> Arc<Self> {
        let inner = Inner {
            settings: gamelog::load_settings(directory),
            state: gamelog::load_state(directory),
            ..Inner::default()
        };
        Arc::new(Self {
            app,
            directory: directory.to_path_buf(),
            inner: Mutex::new(inner),
            wake: tokio::sync::Notify::new(),
            scanning: tokio::sync::Mutex::new(()),
            default_folder,
            stop: AtomicBool::new(false),
        })
    }

    /// Scan forever: every [`SCAN_INTERVAL`], or sooner when woken.
    pub fn request_stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        self.wake.notify_waiters();
    }

    pub async fn run(self: Arc<Self>) {
        loop {
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            self.scan_all().await;
            if self.stop.load(Ordering::SeqCst) {
                break;
            }
            let _ = tokio::time::timeout(SCAN_INTERVAL, self.wake.notified()).await;
        }
    }

    /// Ask for a scan now (after a settings change, sign-in, or resume).
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    pub fn view(&self, profile: Uuid) -> WatchView {
        let inner = self.inner.lock().expect("watcher");
        let settings = inner.settings.get(&profile).cloned().unwrap_or_default();
        let folder = settings
            .folder
            .clone()
            .or_else(|| self.default_folder.clone());
        let mut status = inner.status.get(&profile).cloned().unwrap_or_else(|| {
            WatchStatus::new(if settings.enabled {
                WatchState::Watching
            } else {
                WatchState::Off
            })
        });
        if status.parse_version.is_none() {
            status.parse_version = inner
                .state
                .get(&profile)
                .and_then(|logs| logs.parse_version);
        }
        WatchView {
            enabled: settings.enabled,
            include_older: settings.include_older,
            folder: folder.map(|path| path.display().to_string()),
            folder_is_default: settings.folder.is_none(),
            paused: inner.paused,
            status,
            recent: inner
                .state
                .get(&profile)
                .map(|logs| logs.recent.clone())
                .unwrap_or_default(),
        }
    }

    /// Turn automatic upload on or off for a server. Turning it on needs the
    /// Pilot Stats module turned on first ([`App::enable_module`]), which is
    /// where the browser consent happens.
    pub fn set_enabled(&self, profile: Uuid, enabled: bool) -> Result<WatchView, CoreError> {
        if enabled && !self.app.module_turned_on(profile, MODULE_ID)? {
            return Err(CoreError::msg("turn on Pilot Stats for this server first"));
        }
        self.update_settings(profile, |settings| settings.enabled = enabled)?;
        {
            let mut inner = self.inner.lock().expect("watcher");
            inner.status.remove(&profile);
            inner.throttled_until.remove(&profile);
            inner.characters.remove(&profile);
        }
        self.wake();
        Ok(self.view(profile))
    }

    /// Use `folder` (picked in a native dialog by the shell), or the default
    /// folder when `None`.
    pub fn set_folder(
        &self,
        profile: Uuid,
        folder: Option<PathBuf>,
    ) -> Result<WatchView, CoreError> {
        let folder = match folder {
            Some(path) => {
                let canonical = std::fs::canonicalize(&path)
                    .map_err(|_| CoreError::msg("that folder could not be opened"))?;
                if !canonical.is_dir() {
                    return Err(CoreError::msg("choose a folder"));
                }
                Some(canonical)
            }
            None => None,
        };
        self.update_settings(profile, |settings| settings.folder = folder)?;
        self.inner.lock().expect("watcher").status.remove(&profile);
        self.wake();
        Ok(self.view(profile))
    }

    pub fn set_include_older(&self, profile: Uuid, include: bool) -> Result<WatchView, CoreError> {
        self.update_settings(profile, |settings| settings.include_older = include)?;
        self.wake();
        Ok(self.view(profile))
    }

    /// Queue one scan that re-uploads logs stored under an older parser.
    /// Works once even when automatic upload is off or paused.
    pub fn request_resync(&self, profile: Uuid) {
        self.inner.lock().expect("watcher").resync.insert(profile);
        self.wake();
    }

    /// Pause or resume uploads for every server (the tray's "Pause").
    pub fn set_paused(&self, paused: bool) {
        self.inner.lock().expect("watcher").paused = paused;
        self.wake();
    }

    /// Forget a server (it was removed from the app).
    pub fn forget(&self, profile: Uuid) -> Result<(), CoreError> {
        let (settings, state) = {
            let mut inner = self.inner.lock().expect("watcher");
            inner.settings.remove(&profile);
            inner.state.remove(&profile);
            inner.status.remove(&profile);
            (inner.settings.clone(), inner.state.clone())
        };
        gamelog::save_settings(&self.directory, &settings)?;
        gamelog::save_state(&self.directory, &state)
    }

    fn update_settings(
        &self,
        profile: Uuid,
        change: impl FnOnce(&mut WatchSettings),
    ) -> Result<(), CoreError> {
        let snapshot = {
            let mut inner = self.inner.lock().expect("watcher");
            change(inner.settings.entry(profile).or_default());
            inner.settings.clone()
        };
        gamelog::save_settings(&self.directory, &snapshot)
    }

    async fn scan_all(&self) {
        let profiles: Vec<Uuid> = {
            let inner = self.inner.lock().expect("watcher");
            inner
                .settings
                .iter()
                .filter(|(_, settings)| settings.enabled)
                .map(|(id, _)| *id)
                .collect()
        };
        for profile in profiles {
            let _ = self.scan_once(profile).await;
        }
    }

    /// One scan of one server's folder. Returns (and stores) the status.
    pub async fn scan_once(&self, profile: Uuid) -> WatchStatus {
        let _one_at_a_time = self.scanning.lock().await;
        let now = Utc::now();
        let mut status = self.scan_inner(profile, now).await;
        if status.last_scan.is_none() && status.state == WatchState::Watching {
            status.last_scan = Some(now);
        }
        if status.parse_version.is_none() {
            let inner = self.inner.lock().expect("watcher");
            if let Some(previous) = inner.status.get(&profile) {
                status.parse_version = previous.parse_version;
                status.parser_behind = previous.parser_behind;
            }
            if status.parse_version.is_none() {
                status.parse_version = inner
                    .state
                    .get(&profile)
                    .and_then(|logs| logs.parse_version);
            }
        }
        self.inner
            .lock()
            .expect("watcher")
            .status
            .insert(profile, status.clone());
        status
    }

    async fn scan_inner(&self, profile: Uuid, now: DateTime<Utc>) -> WatchStatus {
        let (settings, paused, throttled_until, force) = {
            let mut inner = self.inner.lock().expect("watcher");
            (
                inner.settings.get(&profile).cloned().unwrap_or_default(),
                inner.paused,
                inner.throttled_until.get(&profile).copied(),
                inner.resync.remove(&profile),
            )
        };
        if !settings.enabled && !force {
            return WatchStatus::new(WatchState::Off);
        }
        if paused && !force {
            return WatchStatus::new(WatchState::Paused);
        }
        if let Some(until) = throttled_until.filter(|until| *until > now) {
            return WatchStatus {
                retry_at: Some(until),
                ..WatchStatus::with_message(WatchState::Throttled, "Pilot Stats asked to slow down")
            };
        }
        let Some(folder) = settings
            .folder
            .clone()
            .or_else(|| self.default_folder.clone())
        else {
            return WatchStatus::with_message(
                WatchState::FolderMissing,
                "no Gamelogs folder found",
            );
        };
        if !folder.is_dir() {
            return WatchStatus::with_message(
                WatchState::FolderMissing,
                "the Gamelogs folder does not exist yet",
            );
        }

        let (owned, server_parse) = match self.owned_characters(profile, now).await {
            Ok(owned) => owned,
            Err(error) => return self.stop(profile, now, error, 0),
        };
        let files = match gamelog::list_logs(&folder) {
            Ok(files) => files,
            Err(error) => return WatchStatus::with_message(WatchState::Error, error.to_string()),
        };

        let mut sent = 0;
        for file in &files {
            if sent >= MAX_UPLOADS_PER_SCAN {
                break;
            }
            let record = self.record_of(profile, &file.name);
            match gamelog::decide_parsed(
                &file,
                record.as_ref(),
                &owned,
                settings.include_older,
                now,
                server_parse,
            ) {
                Decision::Unchanged | Decision::TooOld => continue,
                Decision::TooLarge => {
                    self.remember(profile, &file, None, "too_large", None, None, None);
                    continue;
                }
                Decision::ReadHeader => {}
            }
            let Ok(head) = gamelog::read_head(&folder, &file.name) else {
                continue;
            };
            let character = match gamelog::decide_with_header(&gamelog::parse_header(&head), &owned)
            {
                AfterHeader::Wait => continue,
                AfterHeader::NotGamelog => {
                    self.remember(profile, &file, None, "not_gamelog", None, None, None);
                    continue;
                }
                AfterHeader::OtherCharacter { character } => {
                    self.remember(
                        profile,
                        &file,
                        Some(character),
                        "other_character",
                        None,
                        None,
                        None,
                    );
                    continue;
                }
                AfterHeader::Upload { character } => character,
            };
            let Ok(bytes) = gamelog::read_log(&folder, &file.name, file.size) else {
                continue;
            };
            let body = ModuleBody::File {
                field: "log_file".to_string(),
                file_name: file.name.clone(),
                bytes,
            };
            let response = self
                .app
                .module_request(profile, MODULE_ID, ModuleMethod::Post, "upload", &[], &body)
                .await;
            match response {
                Ok(response) => {
                    let result = response
                        .body
                        .get("result")
                        .and_then(serde_json::Value::as_str)
                        .filter(|code| plain_code(code))
                        .map(str::to_string);
                    let Some(result) = result.filter(|_| matches!(response.status, 200 | 400))
                    else {
                        return WatchStatus::with_message(
                            WatchState::Error,
                            format!("Pilot Stats answered HTTP {}", response.status),
                        );
                    };
                    let new_lines = response
                        .body
                        .get("new_lines")
                        .and_then(serde_json::Value::as_u64);
                    let session = gamelog::session_path(
                        response
                            .body
                            .get("session_url")
                            .and_then(serde_json::Value::as_str),
                    );
                    if result == "not_owned" {
                        self.inner
                            .lock()
                            .expect("watcher")
                            .characters
                            .remove(&profile);
                    }
                    let stamped = gamelog::uploaded_result(&result)
                        .then_some(server_parse)
                        .flatten();
                    self.remember(
                        profile,
                        &file,
                        Some(character),
                        &result,
                        new_lines,
                        session,
                        stamped,
                    );
                    sent += 1;
                }
                Err(error) => return self.stop(profile, now, error, sent),
            }
        }
        let names: Vec<String> = files.iter().map(|file| file.name.clone()).collect();
        self.annotate(
            WatchStatus {
                last_scan: Some(now),
                sent,
                ..WatchStatus::new(WatchState::Watching)
            },
            profile,
            server_parse,
            &names,
        )
    }

    async fn owned_characters(
        &self,
        profile: Uuid,
        now: DateTime<Utc>,
    ) -> Result<(HashSet<String>, Option<u32>), ModuleError> {
        let cached = {
            let inner = self.inner.lock().expect("watcher");
            inner
                .characters
                .get(&profile)
                .map(|(names, fetched)| (names.clone(), *fetched))
        };
        if let Some((names, fetched)) = cached {
            if now - fetched < Duration::minutes(CHARACTERS_MAX_AGE_MINUTES) {
                return Ok((names, self.stored_parse_version(profile)));
            }
        }
        let response = self
            .app
            .module_request(
                profile,
                MODULE_ID,
                ModuleMethod::Get,
                "characters",
                &[],
                &ModuleBody::None,
            )
            .await?;
        if response.status != 200 {
            return Err(ModuleError::Other(CoreError::msg(format!(
                "Pilot Stats answered HTTP {} for the character list",
                response.status
            ))));
        }
        let (names, version) = characters_from_body(&response.body);
        self.inner
            .lock()
            .expect("watcher")
            .characters
            .insert(profile, (names.clone(), now));
        if let Some(version) = version {
            self.store_parse_version(profile, version);
        }
        let version = version.or_else(|| self.stored_parse_version(profile));
        Ok((names, version))
    }

    fn stored_parse_version(&self, profile: Uuid) -> Option<u32> {
        self.inner
            .lock()
            .expect("watcher")
            .state
            .get(&profile)
            .and_then(|logs| logs.parse_version)
    }

    fn store_parse_version(&self, profile: Uuid, version: u32) {
        let snapshot = {
            let mut inner = self.inner.lock().expect("watcher");
            let logs = inner.state.entry(profile).or_default();
            if logs.parse_version == Some(version) {
                return;
            }
            logs.parse_version = Some(version);
            inner.state.clone()
        };
        let _ = gamelog::save_state(&self.directory, &snapshot);
    }

    fn annotate(
        &self,
        mut status: WatchStatus,
        profile: Uuid,
        server_parse: Option<u32>,
        names: &[String],
    ) -> WatchStatus {
        status.parse_version = server_parse;
        status.parser_behind = {
            let inner = self.inner.lock().expect("watcher");
            inner
                .state
                .get(&profile)
                .map(|logs| {
                    names
                        .iter()
                        .filter(|name| {
                            logs.files
                                .get(name.as_str())
                                .is_some_and(|record| gamelog::parser_behind(record, server_parse))
                        })
                        .count()
                })
                .unwrap_or(0)
        };
        status
    }

    fn stop(
        &self,
        profile: Uuid,
        now: DateTime<Utc>,
        error: ModuleError,
        sent: usize,
    ) -> WatchStatus {
        let mut status = match error {
            ModuleError::Throttled { retry_after } => {
                let until = now + Duration::seconds(retry_after as i64);
                self.inner
                    .lock()
                    .expect("watcher")
                    .throttled_until
                    .insert(profile, until);
                WatchStatus {
                    retry_at: Some(until),
                    ..WatchStatus::with_message(
                        WatchState::Throttled,
                        "Pilot Stats asked to slow down",
                    )
                }
            }
            ModuleError::NeedsConsent => WatchStatus::with_message(
                WatchState::NeedsConsent,
                "approve Pilot Stats uploads again in the browser",
            ),
            ModuleError::Forbidden => WatchStatus::with_message(
                WatchState::Forbidden,
                "your account cannot upload to Pilot Stats on this server",
            ),
            ModuleError::SignedOut => {
                WatchStatus::with_message(WatchState::SignedOut, "sign in to upload")
            }
            ModuleError::NotEnabled => WatchStatus::with_message(
                WatchState::ModuleOff,
                "Pilot Stats is not turned on for this server",
            ),
            ModuleError::Other(error) => {
                WatchStatus::with_message(WatchState::Error, error.to_string())
            }
        };
        status.last_scan = Some(now);
        status.sent = sent;
        status
    }

    fn record_of(&self, profile: Uuid, name: &str) -> Option<FileRecord> {
        self.inner
            .lock()
            .expect("watcher")
            .state
            .get(&profile)
            .and_then(|logs| logs.files.get(name).cloned())
    }

    fn remember(
        &self,
        profile: Uuid,
        file: &gamelog::LogFile,
        character: Option<String>,
        result: &str,
        new_lines: Option<u64>,
        session_path: Option<String>,
        parse_version: Option<u32>,
    ) {
        let now = Utc::now();
        let snapshot = {
            let mut inner = self.inner.lock().expect("watcher");
            let logs = inner.state.entry(profile).or_default();
            logs.record(
                &file.name,
                FileRecord {
                    size: file.size,
                    character: character.clone(),
                    result: result.to_string(),
                    at: now,
                    parse_version,
                },
            );
            // Skipped files the user never asked about stay out of the list.
            if !matches!(result, "not_gamelog" | "other_character") {
                logs.push_recent(RecentResult {
                    file: file.name.clone(),
                    character,
                    result: result.to_string(),
                    new_lines,
                    session_path,
                    at: now,
                });
            }
            inner.state.clone()
        };
        let _ = gamelog::save_state(&self.directory, &snapshot);
    }
}

/// Character names plus `parse_version` from `GET characters`.
/// A list of strings and no version (older servers) still works.
pub fn characters_from_body(body: &serde_json::Value) -> (HashSet<String>, Option<u32>) {
    let names = body
        .get("characters")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter(|name| !name.is_empty() && name.chars().count() <= 64)
                .take(500)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let version = body
        .get("parse_version")
        .and_then(serde_json::Value::as_u64)
        .and_then(|value| u32::try_from(value).ok())
        .filter(|value| (1..1_000_000).contains(value));
    (names, version)
}

fn plain_code(code: &str) -> bool {
    (1..=32).contains(&code.len())
        && code
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

#[cfg(test)]
mod tests {
    use super::characters_from_body;
    use serde_json::json;

    #[test]
    fn character_list_keeps_names_when_parse_version_is_absent() {
        let (names, version) = characters_from_body(&json!({ "characters": ["Pilot One"] }));
        assert!(names.contains("Pilot One"));
        assert_eq!(version, None);
        let (names, version) = characters_from_body(&json!({
            "characters": ["Pilot One"],
            "parse_version": 2
        }));
        assert!(names.contains("Pilot One"));
        assert_eq!(version, Some(2));
        let (_, version) = characters_from_body(&json!({ "parse_version": 0 }));
        assert_eq!(version, None);
    }
}

impl App {
    /// Whether the user turned module `id` on for server `profile`.
    pub fn module_turned_on(&self, profile: Uuid, id: &str) -> Result<bool, CoreError> {
        Ok(self
            .profile(profile)?
            .module_scopes
            .iter()
            .any(|scope| modules::module_of_scope(scope) == Some(id)))
    }
}
