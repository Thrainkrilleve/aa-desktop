//! Intel watcher state: local alts, the ticker, and alert rules.
//!
//! The shell tails Chatlogs and Gamelogs and feeds the bytes here. A file
//! error marks the watcher degraded and the loop keeps going.

use crate::alerts::{evaluate, Alert, AlertRules};
use crate::eve_text::decode_log;
use crate::intel_parse::{is_self_status, jump_destination, line_speaker, parse_intel};
use crate::local_chat::{read_local_header, read_local_line};
use crate::new_eden::Map;
use crate::portraits::system_from_location;
use serde::Serialize;
use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

const TICKER_CAP: usize = 200;
/// Identical reports inside this window are one line and one alert.
const DEDUP_SECS: u64 = 5;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct IntelHealth {
    pub state: String,
    pub channels: u32,
    pub alts: u32,
    pub last_event: Option<u64>,
    pub detail: String,
}

/// Watcher facts for the local debug bundle. Paths stay on this computer.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchReport {
    pub watching: bool,
    pub folder: Option<String>,
    pub watched_dirs: Vec<String>,
    pub channels: u32,
    pub parsed_lines: u64,
    pub errors: u32,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AltView {
    pub name: String,
    pub character_id: Option<i64>,
    pub system_id: Option<u32>,
    pub system_name: String,
    pub ship: Option<String>,
    pub jumps: Option<u16>,
    pub safe: bool,
    /// This alt's local log moved most recently.
    pub active: bool,
    /// Jumps from the active character. Zero is the active character.
    pub from_you: Option<u16>,
    /// Jumps to the nearest hostile ticker line. Absent when there is no intel.
    pub hostile_jumps: Option<u16>,
    pub located: bool,
    pub updated_at: Option<u64>,
    /// Seen in a local or game log recently. This is not an ESI online query.
    pub online: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TickerRow {
    pub id: u64,
    pub jumps: Option<u16>,
    pub system: String,
    pub detail: String,
    pub at: u64,
    pub clear: bool,
    /// True when the line was already in the log before the watcher saw it.
    #[serde(default)]
    pub history: bool,
}

#[derive(Debug, Clone)]
struct Alt {
    name: String,
    character_id: Option<i64>,
    system_id: Option<u32>,
    system_name: String,
    ship: Option<String>,
    updated_at: Option<u64>,
}

pub struct IntelHub {
    map: &'static Map,
    rules: AlertRules,
    alts: HashMap<String, Alt>,
    ids_by_name: HashMap<String, i64>,
    ticker: VecDeque<TickerRow>,
    next_id: u64,
    /// `(system, detail, clear)` last accepted, so multi-box copies collapse.
    recent: HashMap<(String, String, bool), u64>,
    /// Byte length, line count, and whether the file has been seen once.
    progress: HashMap<PathBuf, FileCursor>,
    /// Listener named by each log file's header.
    listeners: HashMap<PathBuf, String>,
    channels: u32,
    errors: u32,
    last_event: Option<u64>,
    folder: Option<PathBuf>,
    watching: bool,
}

impl IntelHub {
    pub fn new() -> Self {
        Self {
            map: Map::load(),
            rules: AlertRules::default(),
            alts: HashMap::new(),
            ids_by_name: HashMap::new(),
            ticker: VecDeque::new(),
            next_id: 0,
            recent: HashMap::new(),
            progress: HashMap::new(),
            listeners: HashMap::new(),
            channels: 0,
            errors: 0,
            last_event: None,
            folder: None,
            watching: false,
        }
    }

    pub fn set_folder(&mut self, folder: Option<PathBuf>) {
        self.folder = folder;
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn rules(&self) -> &AlertRules {
        &self.rules
    }

    pub fn set_rules(&mut self, rules: AlertRules) {
        self.rules = rules;
    }

    pub fn note_esi_ids(&mut self, body: &[u8]) {
        for (name, id) in crate::portraits::character_ids(body) {
            self.note_character_id(&name, id);
        }
    }

    pub fn note_character_id(&mut self, name: &str, id: i64) {
        if id <= 0 || name.trim().is_empty() {
            return;
        }
        self.ids_by_name.insert(name.trim().to_lowercase(), id);
        if let Some(alt) = self.alts.get_mut(&name.trim().to_lowercase()) {
            alt.character_id = Some(id);
        }
    }

    /// ESI location, used only when the local log has not named a system yet.
    pub fn note_esi_location(&mut self, name: &str, body: &[u8]) {
        let Some(system_id) = system_from_location(body) else {
            return;
        };
        let Some(system) = self.map.get_id(system_id) else {
            return;
        };
        if !crate::local_chat::accept_listener(
            name,
            self.ids_by_name.contains_key(&name.trim().to_lowercase()),
        ) {
            return;
        }
        let key = name.trim().to_lowercase();
        let alt = self.alts.entry(key).or_insert_with(|| Alt {
            name: name.trim().to_string(),
            character_id: None,
            system_id: None,
            system_name: String::new(),
            ship: None,
            updated_at: None,
        });
        if alt.system_id.is_none() {
            alt.system_id = Some(system.id);
            alt.system_name = system.name.clone();
        }
    }

    /// A scan panicked or a log could not be read. The watcher keeps running.
    pub fn note_fault(&mut self) {
        self.errors = self.errors.saturating_add(1);
        self.watching = true;
    }

    pub fn health(&self) -> IntelHealth {
        let state = if self.folder.is_none() {
            "idle"
        } else if !self.watching || self.errors > 0 {
            "degraded"
        } else {
            "healthy"
        };
        IntelHealth {
            state: state.to_string(),
            channels: self.channels,
            alts: self.alts.len() as u32,
            last_event: self.last_event,
            detail: if self.folder.is_none() {
                "No EVE log folder yet".to_string()
            } else if self.errors > 0 {
                "A log file could not be read. Watching continues.".to_string()
            } else {
                "Watching local and intel logs".to_string()
            },
        }
    }

    pub fn watch_report(&self) -> WatchReport {
        let health = self.health();
        let mut watched_dirs = Vec::new();
        if let Some(root) = &self.folder {
            for child in ["Chatlogs", "Gamelogs"] {
                let path = root.join(child);
                if path.is_dir() {
                    watched_dirs.push(path.display().to_string());
                }
            }
            if watched_dirs.is_empty() && root.is_dir() {
                watched_dirs.push(root.display().to_string());
            }
        }
        WatchReport {
            watching: self.watching,
            folder: self.folder.as_ref().map(|path| path.display().to_string()),
            watched_dirs,
            channels: self.channels,
            parsed_lines: self
                .progress
                .values()
                .map(|cursor| cursor.lines as u64)
                .sum(),
            errors: self.errors,
            detail: health.detail,
        }
    }

    pub fn alts(&self) -> Vec<AltView> {
        let active_name = self.active_name();
        let active_system = active_name.as_ref().and_then(|name| {
            self.alts
                .get(&name.to_lowercase())
                .and_then(|alt| alt.system_id)
        });
        let now = now_secs();
        let mut rows: Vec<AltView> = self
            .alts
            .values()
            .map(|alt| {
                let online = alt
                    .updated_at
                    .is_some_and(|at| now.saturating_sub(at) < 20 * 60);
                let located = online && alt.system_id.is_some();
                let hostile_jumps = if located {
                    self.nearest_hostile(alt.system_id)
                } else {
                    None
                };
                let active = active_name.as_deref() == Some(alt.name.as_str());
                let from_you = if !located {
                    None
                } else if active {
                    Some(0)
                } else {
                    match (active_system, alt.system_id) {
                        (Some(from), Some(to)) => self.map.jumps(from, to),
                        _ => None,
                    }
                };
                AltView {
                    name: alt.name.clone(),
                    character_id: alt
                        .character_id
                        .or_else(|| self.ids_by_name.get(&alt.name.to_lowercase()).copied()),
                    system_id: alt.system_id,
                    system_name: alt.system_name.clone(),
                    ship: alt.ship.clone(),
                    jumps: from_you,
                    safe: located
                        && hostile_jumps
                            .map(|count| count > u16::from(self.rules.max_jumps))
                            .unwrap_or(true),
                    active,
                    from_you,
                    hostile_jumps,
                    located,
                    updated_at: alt.updated_at,
                    online,
                }
            })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    }

    pub fn ticker(&self) -> Vec<TickerRow> {
        self.ticker.iter().cloned().collect()
    }

    /// Read every `.txt` log under Chatlogs and Gamelogs. One bad file
    /// increments the error count and does not stop the others.
    pub fn scan(&mut self) -> Vec<Alert> {
        let Some(root) = self.folder.clone() else {
            self.watching = false;
            return Vec::new();
        };
        self.watching = true;
        let mut alerts = Vec::new();
        for child in ["Chatlogs", "Gamelogs"] {
            let dir = if root.join(child).is_dir() {
                root.join(child)
            } else if child == "Chatlogs" && root.is_dir() {
                root.clone()
            } else {
                continue;
            };
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(_) => {
                    self.errors = self.errors.saturating_add(1);
                    continue;
                }
            };
            let source = if child == "Gamelogs" {
                LogSource::Gamelog
            } else {
                LogSource::Chat
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
                    continue;
                }
                match self.read_file(&path, source) {
                    Ok(found) => alerts.extend(found),
                    Err(_) => self.errors = self.errors.saturating_add(1),
                }
            }
        }
        alerts
    }

    pub fn test_alert(&self) -> Alert {
        let system = self
            .rules
            .pinned_system_id
            .and_then(|id| self.map.get_id(id))
            .or_else(|| {
                self.alts
                    .values()
                    .find_map(|alt| alt.system_id.and_then(|id| self.map.get_id(id)))
            })
            .unwrap_or_else(|| self.map.get_name("Jita").expect("Jita"));
        Alert {
            system_id: system.id,
            system: system.name.clone(),
            jumps: 0,
            detail: "Test alert".to_string(),
            sound: self.rules.sound,
            notify: true,
            test: true,
            tone: "hostile".to_string(),
        }
    }

    fn read_file(&mut self, path: &Path, source: LogSource) -> Result<Vec<Alert>, ()> {
        let meta_len = fs::metadata(path).map_err(|_| ())?.len();
        if let Some(cursor) = self.progress.get(path).copied() {
            if cursor.primed && cursor.len == meta_len {
                return Ok(Vec::new());
            }
        }
        let file = fs::read(path).map_err(|_| ())?;
        let len = file.len() as u64;
        let seen = self.progress.get(path).copied().unwrap_or(FileCursor {
            len: 0,
            lines: 0,
            primed: false,
        });
        let text = decode_log(&file);
        let all: Vec<&str> = text
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .collect();
        let rewind = len < seen.len || seen.lines > all.len();
        let from = if rewind || !seen.primed {
            0
        } else {
            seen.lines
        };
        // The first time a file is seen, everything already in it is history.
        let live = seen.primed && !rewind;
        self.progress.insert(
            path.to_path_buf(),
            FileCursor {
                len,
                lines: all.len(),
                primed: true,
            },
        );
        if let Some(name) = read_local_header(&text) {
            self.listeners.insert(path.to_path_buf(), name.clone());
            self.note_listener(&name);
        }
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("log");
        let channel = channel_label(&text, stem);
        let intel_channel = source == LogSource::Chat && !channel.to_lowercase().contains("local");
        let mut alerts = Vec::new();
        for line in &all[from..] {
            if let Some(name) = line_speaker(line) {
                if self.listeners.get(path).is_none() && source == LogSource::Gamelog {
                    self.listeners.insert(path.to_path_buf(), name.clone());
                    self.note_listener(&name);
                }
            }
            let parsed = read_local_line(line);
            if let Some(name) = parsed.listener.clone() {
                self.listeners.insert(path.to_path_buf(), name.clone());
                self.note_listener(&name);
            }
            if let Some(system) = parsed.system.clone() {
                if let Some(name) = self.listeners.get(path).cloned() {
                    self.note_system(&name, &system);
                }
            }
            if let Some(system) = jump_destination(line) {
                self.note_jump(path, line, &system);
            }
            // Gamelogs and Local are self-location only. Intel channels are opt-in.
            if intel_channel
                && !is_self_status(line)
                && !self.speaker_is_own(line)
                && self.channel_watched(&channel)
            {
                let stamped = eve_stamp(line);
                let within_history = stamped
                    .map(|stamp| now_secs().saturating_sub(stamp) <= HISTORY_WINDOW)
                    .unwrap_or(true);
                if !live && !within_history {
                    continue;
                }
                let alerting = live && self.channel_alerts(&channel) && line_is_fresh(line);
                alerts.extend(self.note_intel(&channel, line, alerting));
            }
            self.last_event = Some(now_secs());
        }
        self.channels = self.rules.channels.iter().filter(|row| row.watch).count() as u32;
        Ok(alerts)
    }

    fn note_jump(&mut self, path: &Path, line: &str, system: &str) {
        let speaker = line_speaker(line).or_else(|| self.listeners.get(path).cloned());
        let name = speaker.or_else(|| self.active_name());
        if let Some(name) = name {
            self.note_listener(&name);
            self.note_system(&name, system);
        }
    }

    fn active_name(&self) -> Option<String> {
        self.alts
            .values()
            .filter(|alt| alt.system_id.is_some())
            .max_by_key(|alt| alt.updated_at.unwrap_or(0))
            .map(|alt| alt.name.clone())
    }

    fn speaker_is_own(&self, line: &str) -> bool {
        let Some(speaker) = line_speaker(line) else {
            return false;
        };
        // A pilot's own jump line is already handled. Their intel posts still count.
        is_self_status(line) && self.alts.contains_key(&speaker.to_lowercase())
    }

    fn channel_watched(&mut self, name: &str) -> bool {
        self.ensure_channel(name).watch
    }

    fn channel_alerts(&mut self, name: &str) -> bool {
        self.ensure_channel(name).alert
    }

    fn ensure_channel(&mut self, name: &str) -> crate::alerts::ChannelWatch {
        if let Some(found) = self
            .rules
            .channels
            .iter()
            .find(|row| row.name.eq_ignore_ascii_case(name))
        {
            return found.clone();
        }
        let row = crate::alerts::ChannelWatch {
            name: name.to_string(),
            watch: true,
            alert: false,
        };
        self.rules.channels.push(row.clone());
        row
    }

    fn note_listener(&mut self, name: &str) {
        let key = name.trim().to_lowercase();
        if !crate::local_chat::accept_listener(name, self.ids_by_name.contains_key(&key)) {
            return;
        }
        let id = self.ids_by_name.get(&key).copied();
        self.alts.entry(key).or_insert_with(|| Alt {
            name: name.to_string(),
            character_id: id,
            system_id: None,
            system_name: String::new(),
            ship: None,
            updated_at: None,
        });
    }

    fn note_system(&mut self, name: &str, spoken: &str) {
        let system = self
            .map
            .systems_in(spoken)
            .into_iter()
            .next()
            .or_else(|| self.map.get_name(spoken.trim()));
        let Some(system) = system else {
            return;
        };
        let key = name.to_lowercase();
        if let Some(alt) = self.alts.get_mut(&key) {
            alt.system_id = Some(system.id);
            alt.system_name = system.name.clone();
            alt.updated_at = Some(now_secs());
        }
    }

    fn note_intel(&mut self, channel: &str, line: &str, live: bool) -> Vec<Alert> {
        let _ = channel;
        if let Some(speaker) = line_speaker(line) {
            if self.alts.contains_key(&speaker.to_lowercase()) && is_self_status(line) {
                return Vec::new();
            }
        }
        let hits = parse_intel(self.map, line);
        let mut alerts = Vec::new();
        let at = now_secs();
        let positions: Vec<u32> = self.alts.values().filter_map(|alt| alt.system_id).collect();
        for hit in hits {
            let signature = (hit.system.clone(), hit.detail.clone(), hit.clear);
            if let Some(seen) = self.recent.get(&signature) {
                if at.saturating_sub(*seen) < DEDUP_SECS {
                    continue;
                }
            }
            self.recent.insert(signature, at);
            self.recent
                .retain(|_, seen| at.saturating_sub(*seen) < DEDUP_SECS);
            let jumps = self.map.jumps_from(
                positions.iter().copied().chain(self.rules.pinned_system_id),
                hit.system_id,
            );
            self.next_id = self.next_id.saturating_add(1);
            self.ticker.push_front(TickerRow {
                id: self.next_id,
                jumps,
                system: hit.system.clone(),
                detail: hit.detail.clone(),
                at,
                clear: hit.clear,
                history: !live,
            });
            while self.ticker.len() > TICKER_CAP {
                self.ticker.pop_back();
            }
            if live {
                if let Some(alert) = evaluate(self.map, &positions, &self.rules, &hit) {
                    alerts.push(alert);
                }
            }
        }
        alerts
    }

    fn nearest_hostile(&self, system: Option<u32>) -> Option<u16> {
        let system = system?;
        self.ticker
            .iter()
            .filter(|row| !row.clear)
            .filter_map(|row| {
                let id = self.map.get_name(&row.system)?.id;
                self.map.jumps(system, id)
            })
            .min()
    }
}

impl Default for IntelHub {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy)]
struct FileCursor {
    len: u64,
    lines: usize,
    primed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LogSource {
    Chat,
    Gamelog,
}

const ALERT_WINDOW: u64 = 2 * 60;
const HISTORY_WINDOW: u64 = 10 * 60;

fn line_is_fresh(line: &str) -> bool {
    match eve_stamp(line) {
        Some(stamp) => {
            let now = now_secs();
            stamp <= now && now.saturating_sub(stamp) <= ALERT_WINDOW
        }
        // A line appended after the file was primed, with no clock, just arrived.
        None => true,
    }
}

fn eve_stamp(line: &str) -> Option<u64> {
    let start = line.find("[ ")? + 2;
    let rest = &line[start..];
    let end = rest.find(" ]")?;
    let text = rest[..end].trim();
    let (date, time) = text.split_once(' ')?;
    let mut dates = date.split('.');
    let year: i32 = dates.next()?.parse().ok()?;
    let month: u32 = dates.next()?.parse().ok()?;
    let day: u32 = dates.next()?.parse().ok()?;
    let mut clock = time.split(':');
    let hour: u32 = clock.next()?.parse().ok()?;
    let minute: u32 = clock.next()?.parse().ok()?;
    let second: u32 = clock.next()?.parse().ok()?;
    chrono::NaiveDate::from_ymd_opt(year, month, day)?
        .and_hms_opt(hour, minute, second)?
        .and_utc()
        .timestamp()
        .try_into()
        .ok()
}

fn channel_label(text: &str, stem: &str) -> String {
    for line in text.lines().take(30) {
        if let Some(name) = line.trim().strip_prefix("Channel Name:") {
            let name = name.trim();
            if !name.is_empty() && name.len() < 80 {
                return name.to_string();
            }
        }
    }
    let mut label = stem.to_string();
    if let Some(cut) = label.rfind('_') {
        let tail = &label[cut + 1..];
        if tail.len() >= 8 && tail.chars().all(|ch| ch.is_ascii_digit()) {
            label.truncate(cut);
            if let Some(cut) = label.rfind('_') {
                let tail = &label[cut + 1..];
                if tail.len() == 8 && tail.chars().all(|ch| ch.is_ascii_digit()) {
                    label.truncate(cut);
                }
            }
        }
    }
    label
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Documents/EVE/logs, or the Steam Proton prefix on Linux.
pub fn default_log_root() -> Option<PathBuf> {
    let documents = dirs::document_dir().map(|dir| dir.join("EVE").join("logs"));
    if let Some(path) = documents.as_ref().filter(|path| path.is_dir()) {
        return Some(path.clone());
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        let proton = [
            ".local/share/Steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs",
            ".steam/steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs",
            ".var/app/com.valvesoftware.Steam/data/Steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs",
        ];
        for relative in proton {
            let path = home.join(relative);
            if path.is_dir() {
                return Some(path);
            }
        }
    }
    documents
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
        bytes
    }

    #[test]
    fn a_rotated_utf16_local_log_tracks_the_alt_and_intel_alerts() {
        let dir = std::env::temp_dir().join(format!("aa-intel-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let chat = dir.join("Chatlogs");
        fs::create_dir_all(&chat).unwrap();
        let local = chat.join("Local_20261129_120000.txt");
        fs::write(
            &local,
            utf16("Listener: Example Pilot\n[ 2026.11.29 12:00:01 ] EVE System > Channel changed to Local : Jita\n"),
        )
        .unwrap();
        let intel = chat.join("Intel_20261129.txt");
        fs::write(&intel, b"Intel > 6 in Perimeter dictor\n").unwrap();

        let mut hub = IntelHub::new();
        hub.set_folder(Some(dir.clone()));
        hub.note_character_id("Example Pilot", 100);
        let jita = Map::load().get_name("Jita").unwrap().id;
        hub.set_rules(crate::alerts::AlertRules {
            pinned_system_id: Some(jita),
            channels: vec![crate::alerts::ChannelWatch {
                name: "Intel".into(),
                watch: true,
                alert: true,
            }],
            ..crate::alerts::AlertRules::default()
        });
        let first = hub.scan();
        assert!(
            first.is_empty(),
            "lines already in the log at first sight are history, not alerts"
        );
        fs::write(
            &intel,
            b"Intel > 6 in Perimeter dictor\nIntel > 4 in Perimeter dictor\n",
        )
        .unwrap();
        let alerts = hub.scan();
        assert_eq!(hub.health().state, "healthy");
        assert!(hub.health().channels >= 1);
        let alt = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Example Pilot")
            .unwrap();
        assert_eq!(alt.system_name, "Jita");
        assert_eq!(alt.character_id, Some(100));
        assert!(!alerts.is_empty(), "Perimeter is one jump from Jita");
        assert_eq!(alerts[0].jumps, 1);

        // Rotation: a shorter replacement is read from the start.
        fs::write(
            &local,
            b"Listener: Example Pilot\nChannel changed to Local : Perimeter\n",
        )
        .unwrap();
        hub.scan();
        let alt = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Example Pilot")
            .unwrap();
        assert_eq!(alt.system_name, "Perimeter");

        hub.note_esi_location("Other Pilot", br#"{"solar_system_id":30000142}"#);
        let other = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Other Pilot")
            .unwrap();
        assert_eq!(other.system_name, "Jita");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn multi_alt_copies_of_one_intel_line_are_one_ticker_row() {
        let dir = std::env::temp_dir().join(format!("aa-intel-dedup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let chat = dir.join("Chatlogs");
        fs::create_dir_all(&chat).unwrap();
        fs::write(
            chat.join("Local_20261130.txt"),
            b"Listener: Example Pilot\nChannel changed to Local : Jita\n",
        )
        .unwrap();
        let line = b"Intel > 6 in Perimeter dictor\n";
        fs::write(
            chat.join("Intel_alpha.txt"),
            [line.as_slice(), line.as_slice()].concat(),
        )
        .unwrap();
        fs::write(chat.join("Intel_bravo.txt"), line).unwrap();

        let mut hub = IntelHub::new();
        hub.set_folder(Some(dir.clone()));
        let jita = Map::load().get_name("Jita").unwrap().id;
        hub.set_rules(crate::alerts::AlertRules {
            pinned_system_id: Some(jita),
            channels: vec![
                crate::alerts::ChannelWatch {
                    name: "Intel_alpha".into(),
                    watch: true,
                    alert: true,
                },
                crate::alerts::ChannelWatch {
                    name: "Intel_bravo".into(),
                    watch: true,
                    alert: true,
                },
            ],
            ..crate::alerts::AlertRules::default()
        });
        let first = hub.scan();
        assert!(first.is_empty(), "the copies were already on disk");
        let history = hub.ticker();
        assert_eq!(
            history.len(),
            1,
            "three copies of one line are one ticker row"
        );
        assert!(history[0].history);
        fs::write(
            chat.join("Intel_alpha.txt"),
            b"Intel > 6 in Perimeter dictor\nIntel > 6 in Perimeter dictor\nIntel > cyno in Jita\n",
        )
        .unwrap();
        let alerts = hub.scan();
        let ticker = hub.ticker();
        assert_eq!(alerts.len(), 1, "only the newly appended line alerts");
        assert_eq!(alerts[0].system, "Jita");
        assert!(ticker
            .iter()
            .any(|row| row.system == "Perimeter" && row.history));
        assert_eq!(ticker[0].system, "Jita");
        assert!(!ticker[0].history);

        assert!(ticker.len() >= 2, "a different report is kept");
        let mut ids: Vec<u64> = ticker.iter().map(|row| row.id).collect();
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "ticker ids are unique");
        assert!(ids.iter().all(|id| *id > 0));
        assert!(!alerts.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_self_jump_updates_location_and_is_not_hostile_intel() {
        let dir = std::env::temp_dir().join(format!("aa-intel-jump-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let chat = dir.join("Chatlogs");
        let games = dir.join("Gamelogs");
        fs::create_dir_all(&chat).unwrap();
        fs::create_dir_all(&games).unwrap();
        fs::write(
            chat.join("Local_20261130_231600.txt"),
            b"Listener: Example Pilot\nChannel Name: Local\n[ 2026.11.30 23:16:00 ] EVE System > Channel changed to Local : Hirtamon\n",
        )
        .unwrap();
        fs::write(
            games.join("20261130_231627.txt"),
            b"[ 2026.11.30 23:16:27 ] (None) Jumping from Hirtamon to Ansila\n",
        )
        .unwrap();
        let mut hub = IntelHub::new();
        hub.set_folder(Some(dir.clone()));
        let jita = Map::load().get_name("Jita").unwrap().id;
        hub.set_rules(crate::alerts::AlertRules {
            pinned_system_id: Some(jita),
            ..crate::alerts::AlertRules::default()
        });
        let alerts = hub.scan();
        assert!(
            alerts.is_empty(),
            "Jumping from Hirtamon to Ansila must not alert"
        );
        assert!(
            hub.ticker().is_empty(),
            "a self jump must not enter the intel ticker"
        );
        let alt = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Example Pilot")
            .unwrap();
        assert_eq!(alt.system_name, "Ansila");
        assert!(alt.active);
        assert!(alt.located);
        assert_eq!(alt.from_you, Some(0));
        assert!(alt.hostile_jumps.is_none());
        assert!(!alt.safe || alt.hostile_jumps.is_none());

        // A second scan of the same bytes stays quiet, and an unknown location is not Safe.
        assert!(hub.scan().is_empty());
        hub.note_listener("Other Pilot");
        let other = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Other Pilot")
            .unwrap();
        assert!(!other.located);
        assert!(!other.safe);
        assert!(other.hostile_jumps.is_none());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn junk_listeners_are_dropped_and_a_stale_alt_has_no_distance() {
        let mut hub = IntelHub::new();
        hub.note_listener("info");
        hub.note_listener("local");
        assert!(hub.alts().is_empty());
        hub.note_character_id("Rex", 91234567);
        hub.note_listener("Rex");
        assert!(hub.alts().iter().any(|alt| alt.name == "Rex"));
        hub.note_listener("Example Pilot");
        hub.note_system("Example Pilot", "Jita");
        hub.alts.get_mut("example pilot").unwrap().updated_at = Some(1);
        let stale = hub
            .alts()
            .into_iter()
            .find(|alt| alt.name == "Example Pilot")
            .unwrap();
        assert!(!stale.online);
        assert!(!stale.located);
        assert!(stale.hostile_jumps.is_none());
        assert!(stale.from_you.is_none());
        assert!(stale.jumps.is_none());
    }
}
