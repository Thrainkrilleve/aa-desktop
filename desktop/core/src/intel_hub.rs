//! Intel watcher state: local alts, the ticker, and alert rules.
//!
//! The shell tails Chatlogs and Gamelogs and feeds the bytes here. A file
//! error marks the watcher degraded and the loop keeps going.

use crate::alerts::{evaluate, Alert, AlertRules};
use crate::eve_text::decode_log;
use crate::intel_parse::parse_intel;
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
}

#[derive(Debug, Clone)]
struct Alt {
    name: String,
    character_id: Option<i64>,
    system_id: Option<u32>,
    system_name: String,
    ship: Option<String>,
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
    /// Byte length and line count already consumed for each log file.
    progress: HashMap<PathBuf, (u64, usize)>,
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
        let key = name.trim().to_lowercase();
        let alt = self.alts.entry(key).or_insert_with(|| Alt {
            name: name.trim().to_string(),
            character_id: None,
            system_id: None,
            system_name: String::new(),
            ship: None,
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

    pub fn alts(&self) -> Vec<AltView> {
        let mut rows: Vec<AltView> = self
            .alts
            .values()
            .map(|alt| {
                let jumps = self.nearest_hostile(alt.system_id);
                AltView {
                    name: alt.name.clone(),
                    character_id: alt
                        .character_id
                        .or_else(|| self.ids_by_name.get(&alt.name.to_lowercase()).copied()),
                    system_id: alt.system_id,
                    system_name: alt.system_name.clone(),
                    ship: alt.ship.clone(),
                    jumps,
                    safe: jumps
                        .map(|count| count > u16::from(self.rules.max_jumps))
                        .unwrap_or(true),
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
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
                    continue;
                }
                match self.read_file(&path) {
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
        }
    }

    fn read_file(&mut self, path: &Path) -> Result<Vec<Alert>, ()> {
        let file = fs::read(path).map_err(|_| ())?;
        let len = file.len() as u64;
        let (seen_len, seen_lines) = self.progress.get(path).copied().unwrap_or((0, 0));
        let text = decode_log(&file);
        let all: Vec<&str> = text
            .lines()
            .map(str::trim_end)
            .filter(|line| !line.is_empty())
            .collect();
        let from = if len < seen_len || seen_lines > all.len() {
            0
        } else {
            seen_lines
        };
        self.progress.insert(path.to_path_buf(), (len, all.len()));
        if let Some(name) = read_local_header(&text) {
            self.listeners.insert(path.to_path_buf(), name.clone());
            self.note_listener(&name);
        }
        let mut alerts = Vec::new();
        let channel = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or("log");
        let intel = !channel.to_lowercase().contains("local");
        for line in &all[from..] {
            let parsed = read_local_line(line);
            if let Some(name) = parsed.listener.clone() {
                self.listeners.insert(path.to_path_buf(), name.clone());
                self.note_listener(&name);
            }
            if let Some(system) = parsed.system {
                if let Some(name) = self.listeners.get(path).cloned() {
                    self.note_system(&name, &system);
                }
            }
            if intel {
                alerts.extend(self.note_intel(channel, line));
            }
            self.last_event = Some(now_secs());
        }
        self.channels = self.progress.len() as u32;
        Ok(alerts)
    }

    fn note_listener(&mut self, name: &str) {
        let key = name.to_lowercase();
        let id = self.ids_by_name.get(&key).copied();
        self.alts.entry(key).or_insert_with(|| Alt {
            name: name.to_string(),
            character_id: id,
            system_id: None,
            system_name: String::new(),
            ship: None,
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
        }
    }

    fn note_intel(&mut self, channel: &str, line: &str) -> Vec<Alert> {
        let _ = channel;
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
            });
            while self.ticker.len() > TICKER_CAP {
                self.ticker.pop_back();
            }
            if let Some(alert) = evaluate(self.map, &positions, &self.rules, &hit) {
                alerts.push(alert);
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
            ..crate::alerts::AlertRules::default()
        });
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
            ..crate::alerts::AlertRules::default()
        });
        let alerts = hub.scan();
        let ticker = hub.ticker();
        assert_eq!(
            ticker.len(),
            1,
            "three copies of one line are one ticker row"
        );
        assert_eq!(alerts.len(), 1, "the copies raise one alert");
        assert_eq!(ticker[0].id, 1);
        assert_eq!(ticker[0].system, "Perimeter");

        fs::write(chat.join("Intel_alpha.txt"), b"Intel > cyno in Jita\n").unwrap();
        let alerts = hub.scan();
        let ticker = hub.ticker();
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
}
