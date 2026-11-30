//! EVE Gamelog files: the header, which files to send, and what was sent.
//!
//! Nothing here talks to the network. [`crate::watcher`] runs the scans and
//! the uploads. The webview never sees a path or a file's contents; it gets
//! the status and result list the watcher builds from this module.
//!
//! What is stored on disk (app data directory):
//! * `watcher.json`: per server, whether automatic upload is on, the folder,
//!   and "include older logs". No tokens.
//! * `gamelogs.json`: per server, file name -> size last sent, character,
//!   and the last result, plus a short list of recent results. No log
//!   contents and no tokens.

use crate::CoreError;
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// Pilot Stats rejects files over 25 MiB; the watcher does not send them.
pub const MAX_LOG_BYTES: u64 = 25 * 1024 * 1024;
/// Logs last written more than this many days ago are skipped unless the
/// user turned on "include older logs" (matches the web scanner).
pub const RECENT_DAYS: i64 = 7;
const HEADER_BYTES: usize = 4096;
const HEADER_LINES: usize = 6;
const MAX_FILES_PER_SCAN: usize = 5000;
const MAX_TRACKED_FILES: usize = 4000;
const MAX_RECENT: usize = 50;

/// The `Listener:` and `Session Started:` of a Gamelog header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub character: String,
    pub session_started: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HeaderRead {
    Gamelog(Header),
    /// Not a Gamelog (no `Gamelog` title or no `Listener:` in the header).
    NotGamelog,
    /// Too short to tell yet; EVE may still be writing the header.
    Incomplete,
}

/// Read a header from the first bytes of a file, the same way Pilot Stats
/// does (first six lines), and also require the `Gamelog` title line so chat
/// logs and other text files are never sent.
///
/// The header sits between two lines of dashes. Once both are written the
/// header is complete: a log the client wrote before a character was picked
/// has a title and `Session Started:` but no `Listener:`, and never gets one.
pub fn parse_header(bytes: &[u8]) -> HeaderRead {
    let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes);
    let text = String::from_utf8_lossy(bytes);
    let complete_lines = text.matches('\n').count();
    let mut title = false;
    let mut character = None;
    let mut session_started = None;
    let mut rules = 0;
    // Only lines ending in a newline count; the last one may be half-written.
    for line in text
        .split_inclusive('\n')
        .filter(|line| line.ends_with('\n'))
        .take(HEADER_LINES)
    {
        let line = line.trim();
        if line.len() >= 10 && line.bytes().all(|b| b == b'-') {
            rules += 1;
        } else if line == "Gamelog" {
            title = true;
        } else if let Some(value) = line.strip_prefix("Listener:") {
            let value = value.trim();
            if valid_character_name(value) {
                character = Some(value.to_string());
            }
        } else if let Some(value) = line.strip_prefix("Session Started:") {
            let value = value.trim();
            if !value.is_empty() && value.len() <= 32 {
                session_started = Some(value.to_string());
            }
        }
    }
    match (title, character) {
        (true, Some(character)) => HeaderRead::Gamelog(Header {
            character,
            session_started,
        }),
        _ if rules < 2 && complete_lines < HEADER_LINES && bytes.len() < HEADER_BYTES => {
            HeaderRead::Incomplete
        }
        _ => HeaderRead::NotGamelog,
    }
}

fn valid_character_name(value: &str) -> bool {
    // EVE names are 3 to 37 characters; allow a little slack, no controls.
    let count = value.chars().count();
    (1..=64).contains(&count) && !value.chars().any(char::is_control)
}

/// `YYYYMMDD_HHMMSS[_id].txt`-style names: plain characters only, `.txt`.
pub fn valid_log_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    (5..=128).contains(&name.len())
        && lower.ends_with(".txt")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
        && !name.starts_with('.')
}

/// One `.txt` file in the folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogFile {
    pub name: String,
    pub size: u64,
    pub modified: DateTime<Utc>,
}

/// The `.txt` files directly in `folder`, oldest first. Symlinks,
/// subfolders, and odd names are skipped.
pub fn list_logs(folder: &Path) -> Result<Vec<LogFile>, CoreError> {
    let entries = fs::read_dir(folder)
        .map_err(|_| CoreError::msg("the Gamelogs folder could not be read"))?;
    let mut files = Vec::new();
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_file() || kind.is_symlink() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if !valid_log_name(&name) {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        let modified = metadata
            .modified()
            .map(DateTime::<Utc>::from)
            .unwrap_or_else(|_| Utc::now());
        files.push(LogFile {
            name,
            size: metadata.len(),
            modified,
        });
    }
    files.sort_by(|left, right| {
        left.modified
            .cmp(&right.modified)
            .then(left.name.cmp(&right.name))
    });
    if files.len() > MAX_FILES_PER_SCAN {
        let excess = files.len() - MAX_FILES_PER_SCAN;
        files.drain(..excess);
    }
    Ok(files)
}

/// The first bytes of a log, for [`parse_header`].
pub fn read_head(folder: &Path, name: &str) -> Result<Vec<u8>, CoreError> {
    let mut file = open_log(folder, name)?;
    let mut buffer = vec![0u8; HEADER_BYTES];
    let mut filled = 0;
    while filled < buffer.len() {
        let count = file
            .read(&mut buffer[filled..])
            .map_err(|_| CoreError::msg("a Gamelog could not be read"))?;
        if count == 0 {
            break;
        }
        filled += count;
    }
    buffer.truncate(filled);
    Ok(buffer)
}

/// Up to `size` bytes of a log: the part that existed when it was listed.
/// EVE may still be appending; the rest goes with the next upload.
pub fn read_log(folder: &Path, name: &str, size: u64) -> Result<Vec<u8>, CoreError> {
    if size > MAX_LOG_BYTES {
        return Err(CoreError::msg("the Gamelog is too large to send"));
    }
    let file = open_log(folder, name)?;
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(size)
        .read_to_end(&mut bytes)
        .map_err(|_| CoreError::msg("a Gamelog could not be read"))?;
    Ok(bytes)
}

fn open_log(folder: &Path, name: &str) -> Result<fs::File, CoreError> {
    if !valid_log_name(name) {
        return Err(CoreError::msg("that is not a Gamelog file name"));
    }
    let path = folder.join(name);
    let metadata =
        fs::symlink_metadata(&path).map_err(|_| CoreError::msg("a Gamelog could not be read"))?;
    if !metadata.file_type().is_file() {
        return Err(CoreError::msg("a Gamelog could not be read"));
    }
    fs::File::open(&path).map_err(|_| CoreError::msg("a Gamelog could not be read"))
}

/// What happened to a file, kept in `gamelogs.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FileRecord {
    /// Bytes of the file the last decision was about.
    pub size: u64,
    pub character: Option<String>,
    /// A Pilot Stats result code (`created`, `updated`, `no_new_lines`, ...)
    /// or a local one: `not_gamelog`, `other_character`, `too_large`.
    pub result: String,
    pub at: DateTime<Utc>,
    /// Parser version the server reported when this file was last uploaded.
    /// Missing on records written before that was tracked.
    #[serde(default)]
    pub parse_version: Option<u32>,
}

/// One line of the recent-results list the panel shows.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecentResult {
    pub file: String,
    pub character: Option<String>,
    pub result: String,
    pub new_lines: Option<u64>,
    /// Site path of the session page (`/pilotstats/session/<n>/`), if any.
    pub session_path: Option<String>,
    pub at: DateTime<Utc>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerLogs {
    #[serde(default)]
    pub files: BTreeMap<String, FileRecord>,
    #[serde(default)]
    pub recent: Vec<RecentResult>,
    /// Latest `parse_version` from `GET characters` for this server.
    #[serde(default)]
    pub parse_version: Option<u32>,
}

impl ServerLogs {
    pub fn record(&mut self, name: &str, record: FileRecord) {
        self.files.insert(name.to_string(), record);
        if self.files.len() > MAX_TRACKED_FILES {
            let mut by_age: Vec<(DateTime<Utc>, String)> = self
                .files
                .iter()
                .map(|(name, record)| (record.at, name.clone()))
                .collect();
            by_age.sort();
            for (_, name) in by_age
                .into_iter()
                .take(self.files.len() - MAX_TRACKED_FILES)
            {
                self.files.remove(&name);
            }
        }
    }

    pub fn push_recent(&mut self, result: RecentResult) {
        self.recent.insert(0, result);
        self.recent.truncate(MAX_RECENT);
    }
}

/// What to do with one listed file this scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decision {
    /// Nothing new since the last decision.
    Unchanged,
    /// Last written before the recent window.
    TooOld,
    /// Over [`MAX_LOG_BYTES`].
    TooLarge,
    /// Read the header (and then decide with [`decide_with_header`]).
    ReadHeader,
}

/// Results that mean the server already has this log, so a newer parser
/// should see the file again.
pub fn uploaded_result(result: &str) -> bool {
    matches!(
        result,
        "created" | "updated" | "no_new_lines" | "duplicate" | "no_combat"
    )
}

/// The server's parser moved past the version stored with this upload.
/// A record with no version was uploaded before versions were tracked.
pub fn parser_behind(record: &FileRecord, server: Option<u32>) -> bool {
    let Some(server) = server else {
        return false;
    };
    if !uploaded_result(&record.result) {
        return false;
    }
    match record.parse_version {
        Some(was) => was < server,
        None => true,
    }
}

/// The decision when the server has not reported a parser version. Tests
/// cover this path; the watcher calls [`decide_parsed`] with the live version.
#[cfg(test)]
fn decide(
    file: &LogFile,
    record: Option<&FileRecord>,
    owned: &HashSet<String>,
    include_older: bool,
    now: DateTime<Utc>,
) -> Decision {
    decide_parsed(file, record, owned, include_older, now, None)
}

pub fn decide_parsed(
    file: &LogFile,
    record: Option<&FileRecord>,
    owned: &HashSet<String>,
    include_older: bool,
    now: DateTime<Utc>,
    server_parse: Option<u32>,
) -> Decision {
    let stale = record.is_some_and(|record| parser_behind(record, server_parse));
    if let Some(record) = record {
        let reconsider = record.result == "other_character"
            && record
                .character
                .as_ref()
                .is_some_and(|name| owned.contains(name));
        // Same size as last time: nothing new, unless the character has since
        // become one of the user's own, or the server parser is newer.
        // A smaller file was replaced; send it.
        if record.size == file.size && !reconsider && !stale {
            return Decision::Unchanged;
        }
        if record.result == "not_gamelog" && file.size >= record.size && !stale {
            return Decision::Unchanged;
        }
    }
    // An already-uploaded log is sent again when the parser moves, even if
    // the file itself is older than the first-upload window.
    if !stale && !include_older && file.modified < now - Duration::days(RECENT_DAYS) {
        return Decision::TooOld;
    }
    if file.size > MAX_LOG_BYTES {
        return Decision::TooLarge;
    }
    if file.size == 0 {
        return Decision::Unchanged;
    }
    Decision::ReadHeader
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AfterHeader {
    Upload {
        character: String,
    },
    /// Header not written yet; look again next scan.
    Wait,
    NotGamelog,
    OtherCharacter {
        character: String,
    },
}

pub fn decide_with_header(header: &HeaderRead, owned: &HashSet<String>) -> AfterHeader {
    match header {
        HeaderRead::Incomplete => AfterHeader::Wait,
        HeaderRead::NotGamelog => AfterHeader::NotGamelog,
        HeaderRead::Gamelog(header) if owned.contains(&header.character) => AfterHeader::Upload {
            character: header.character.clone(),
        },
        HeaderRead::Gamelog(header) => AfterHeader::OtherCharacter {
            character: header.character.clone(),
        },
    }
}

/// Per-server watcher settings, in `watcher.json`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct WatchSettings {
    #[serde(default)]
    pub enabled: bool,
    /// Chosen in a native folder dialog. `None` means the default folder.
    #[serde(default)]
    pub folder: Option<PathBuf>,
    #[serde(default)]
    pub include_older: bool,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct SettingsDisk {
    version: u32,
    #[serde(default)]
    servers: BTreeMap<Uuid, WatchSettings>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StateDisk {
    version: u32,
    #[serde(default)]
    servers: BTreeMap<Uuid, ServerLogs>,
}

pub fn load_settings(directory: &Path) -> BTreeMap<Uuid, WatchSettings> {
    read_json::<SettingsDisk>(&directory.join("watcher.json"))
        .filter(|disk| disk.version == 1)
        .map(|disk| disk.servers)
        .unwrap_or_default()
}

pub fn save_settings(
    directory: &Path,
    servers: &BTreeMap<Uuid, WatchSettings>,
) -> Result<(), CoreError> {
    write_json(
        &directory.join("watcher.json"),
        &SettingsDisk {
            version: 1,
            servers: servers.clone(),
        },
    )
}

pub fn load_state(directory: &Path) -> BTreeMap<Uuid, ServerLogs> {
    let mut servers = read_json::<StateDisk>(&directory.join("gamelogs.json"))
        .filter(|disk| disk.version == 1)
        .map(|disk| disk.servers)
        .unwrap_or_default();
    // Never trust a name from disk to become a path component.
    for logs in servers.values_mut() {
        logs.files.retain(|name, _| valid_log_name(name));
        logs.recent.retain(|recent| valid_log_name(&recent.file));
        logs.recent.truncate(MAX_RECENT);
    }
    servers
}

pub fn save_state(directory: &Path, servers: &BTreeMap<Uuid, ServerLogs>) -> Result<(), CoreError> {
    write_json(
        &directory.join("gamelogs.json"),
        &StateDisk {
            version: 1,
            servers: servers.clone(),
        },
    )
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    let bytes = fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), CoreError> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|_| CoreError::msg("could not save the Gamelog watcher state"))?;
    let lower = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    if ["access_token", "refresh_token", "id_token", "bearer "]
        .iter()
        .any(|marker| lower.contains(marker))
    {
        return Err(CoreError::msg(
            "refusing to write the Gamelog watcher state",
        ));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|_| CoreError::msg("could not save the Gamelog watcher state"))?;
    }
    let temp = path.with_extension("json.tmp");
    fs::write(&temp, bytes)
        .map_err(|_| CoreError::msg("could not save the Gamelog watcher state"))?;
    fs::rename(&temp, path).map_err(|_| CoreError::msg("could not save the Gamelog watcher state"))
}

/// Where EVE writes Gamelogs on this machine, if it can be found: the OS
/// Documents folder (which follows a OneDrive redirect on Windows) and, on
/// Linux, the Steam / Proton prefix. Falls back to the Documents path so the
/// shell can show where it looked.
pub fn default_folder() -> Option<PathBuf> {
    let documents = dirs::document_dir().map(|dir| dir.join("EVE").join("logs").join("Gamelogs"));
    if let Some(path) = documents.as_ref().filter(|path| path.is_dir()) {
        return Some(path.clone());
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        let proton = [
            ".local/share/Steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs/Gamelogs",
            ".steam/steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs/Gamelogs",
            ".var/app/com.valvesoftware.Steam/data/Steam/steamapps/compatdata/8500/pfx/drive_c/users/steamuser/Documents/EVE/logs/Gamelogs",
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

/// A site path from a Pilot Stats `session_url`, if it is a plain
/// same-origin path.
pub fn session_path(value: Option<&str>) -> Option<String> {
    let value = value?;
    let ok = value.starts_with('/')
        && !value.starts_with("//")
        && value.len() <= 200
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'-' | b'.'));
    ok.then(|| value.to_string())
}

/// Session id from a Pilot Stats session path the upload response returned.
/// Accepts `/pilotstats/sessions/<id>/` and the older `/pilotstats/session/<id>/`.
/// The shell keeps the path and opens it in the browser; only tests need the id.
#[cfg(test)]
fn session_id(path: Option<&str>) -> Option<i64> {
    let path = path?;
    let rest = path
        .strip_prefix("/pilotstats/sessions/")
        .or_else(|| path.strip_prefix("/pilotstats/session/"))?;
    let id = rest.strip_suffix('/')?;
    if id.is_empty()
        || id.len() > 12
        || !id.bytes().all(|byte| byte.is_ascii_digit())
        || id.starts_with('0')
    {
        return None;
    }
    id.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "------------------------------------------------------------\r\n  Gamelog\r\n  Listener: Example Pilot\r\n  Session Started: 2026.09.14 22:27:51\r\n------------------------------------------------------------\r\n[ 2026.09.14 23:14:14 ] (combat) <b>1022</b> to Example Rat\r\n";

    fn owned() -> HashSet<String> {
        HashSet::from(["Example Pilot".to_string()])
    }

    fn file(size: u64, days_ago: i64) -> LogFile {
        LogFile {
            name: "20260914_222751_1000000099.txt".to_string(),
            size,
            modified: Utc::now() - Duration::days(days_ago),
        }
    }

    fn record(size: u64, result: &str, character: Option<&str>) -> FileRecord {
        FileRecord {
            size,
            character: character.map(str::to_string),
            result: result.to_string(),
            at: Utc::now(),
            parse_version: None,
        }
    }

    #[test]
    fn reads_a_gamelog_header() {
        let read = parse_header(LOG.as_bytes());
        assert_eq!(
            read,
            HeaderRead::Gamelog(Header {
                character: "Example Pilot".to_string(),
                session_started: Some("2026.09.14 22:27:51".to_string()),
            })
        );
        let mut bom = b"\xEF\xBB\xBF".to_vec();
        bom.extend_from_slice(LOG.as_bytes());
        assert!(matches!(parse_header(&bom), HeaderRead::Gamelog(_)));
    }

    #[test]
    fn chat_logs_and_other_text_are_not_gamelogs() {
        let chat = "\r\n\r\n---------------------------------------------------------------\r\n\r\n  Channel ID:      local\r\n  Channel Name:    Local\r\n  Listener:        Example Pilot\r\n  Session started: 2026.09.14 22:27:51\r\n---------------------------------------------------------------\r\n";
        assert_eq!(parse_header(chat.as_bytes()), HeaderRead::NotGamelog);
        let text = "a\nb\nc\nd\ne\nf\ng\n";
        assert_eq!(parse_header(text.as_bytes()), HeaderRead::NotGamelog);
        let big = vec![b'x'; HEADER_BYTES];
        assert_eq!(parse_header(&big), HeaderRead::NotGamelog);
    }

    #[test]
    fn a_log_from_before_character_select_is_not_a_gamelog() {
        // The client writes this at start-up, before a character is picked.
        let launcher = "------------------------------------------------------------\r\n  Gamelog\r\n  Session Started: 2026.10.11 19:55:24\r\n------------------------------------------------------------\r\n";
        assert_eq!(parse_header(launcher.as_bytes()), HeaderRead::NotGamelog);
        // Until the closing line is written, it may still get a Listener.
        let partial = "------------------------------------------------------------\r\n  Gamelog\r\n  Session Started: 2026.10.11 19:55:24\r\n";
        assert_eq!(parse_header(partial.as_bytes()), HeaderRead::Incomplete);
        let half_line = format!("{partial}  Listener: Exam");
        assert_eq!(parse_header(half_line.as_bytes()), HeaderRead::Incomplete);
    }

    #[test]
    fn a_half_written_header_waits() {
        assert_eq!(
            parse_header(b"-----\r\n  Gamelog\r\n"),
            HeaderRead::Incomplete
        );
        assert_eq!(parse_header(b""), HeaderRead::Incomplete);
    }

    #[test]
    fn log_names_are_plain() {
        assert!(valid_log_name("20260914_222751_1000000099.txt"));
        assert!(valid_log_name("20260914_222751.TXT"));
        for bad in [
            "../x.txt",
            "a/b.txt",
            "a\\b.txt",
            ".hidden.txt",
            "notes.log",
            "x y.txt",
            "C:x.txt",
            "a.txt:stream",
            ".txt",
        ] {
            assert!(!valid_log_name(bad), "{bad}");
        }
    }

    #[test]
    fn decisions_follow_size_and_age() {
        let now = Utc::now();
        let mine = owned();
        // New file.
        assert_eq!(
            decide(&file(500, 0), None, &mine, false, now),
            Decision::ReadHeader
        );
        // Unchanged.
        let sent = record(500, "created", Some("Example Pilot"));
        assert_eq!(
            decide(&file(500, 0), Some(&sent), &mine, false, now),
            Decision::Unchanged
        );
        // Grown.
        assert_eq!(
            decide(&file(900, 0), Some(&sent), &mine, false, now),
            Decision::ReadHeader
        );
        // Shrunk (replaced): send again.
        assert_eq!(
            decide(&file(100, 0), Some(&sent), &mine, false, now),
            Decision::ReadHeader
        );
        // Old, unless "include older".
        assert_eq!(
            decide(&file(500, 8), None, &mine, false, now),
            Decision::TooOld
        );
        assert_eq!(
            decide(&file(500, 8), None, &mine, true, now),
            Decision::ReadHeader
        );
        // Too large.
        assert_eq!(
            decide(&file(MAX_LOG_BYTES + 1, 0), None, &mine, false, now),
            Decision::TooLarge
        );
        // Empty.
        assert_eq!(
            decide(&file(0, 0), None, &mine, false, now),
            Decision::Unchanged
        );
        // Not a Gamelog stays skipped while it only grows.
        let chat = record(500, "not_gamelog", None);
        assert_eq!(
            decide(&file(900, 0), Some(&chat), &mine, false, now),
            Decision::Unchanged
        );
    }

    #[test]
    fn another_characters_log_is_reconsidered_once_it_is_owned() {
        let now = Utc::now();
        let other = record(500, "other_character", Some("Example Alt"));
        assert_eq!(
            decide(&file(500, 0), Some(&other), &owned(), false, now),
            Decision::Unchanged
        );
        let mut more = owned();
        more.insert("Example Alt".to_string());
        assert_eq!(
            decide(&file(500, 0), Some(&other), &more, false, now),
            Decision::ReadHeader
        );
    }

    #[test]
    fn an_older_parser_version_sends_the_log_again() {
        let mut sent = record(500, "created", Some("Example Pilot"));
        sent.parse_version = Some(1);
        let now = Utc::now();
        assert_eq!(
            decide_parsed(&file(500, 0), Some(&sent), &owned(), false, now, Some(1)),
            Decision::Unchanged
        );
        assert_eq!(
            decide_parsed(&file(500, 0), Some(&sent), &owned(), false, now, Some(2)),
            Decision::ReadHeader
        );
        // Recorded before versions existed: still worth sending once.
        sent.parse_version = None;
        assert!(parser_behind(&sent, Some(2)));
        assert_eq!(
            decide_parsed(&file(500, 30), Some(&sent), &owned(), false, now, Some(2)),
            Decision::ReadHeader
        );
        let mut skipped = record(500, "other_character", Some("Someone Else"));
        skipped.parse_version = Some(1);
        assert!(!parser_behind(&skipped, Some(2)));
        assert_eq!(
            decide_parsed(&file(500, 0), Some(&skipped), &owned(), false, now, Some(2)),
            Decision::Unchanged
        );
    }

    #[test]
    fn only_owned_characters_are_uploaded() {
        let header = parse_header(LOG.as_bytes());
        assert_eq!(
            decide_with_header(&header, &owned()),
            AfterHeader::Upload {
                character: "Example Pilot".to_string()
            }
        );
        assert_eq!(
            decide_with_header(&header, &HashSet::new()),
            AfterHeader::OtherCharacter {
                character: "Example Pilot".to_string()
            }
        );
        assert_eq!(
            decide_with_header(&HeaderRead::Incomplete, &owned()),
            AfterHeader::Wait
        );
    }

    #[test]
    fn listing_reads_only_plain_txt_files() {
        let dir = std::env::temp_dir().join(format!("aa-desktop-gamelogs-{}", Uuid::new_v4()));
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("20260914_222751_1.txt"), LOG).unwrap();
        fs::write(dir.join("notes.md"), "x").unwrap();
        fs::write(dir.join("sub").join("20260914_222751_2.txt"), LOG).unwrap();
        let files = list_logs(&dir).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "20260914_222751_1.txt");
        assert_eq!(files[0].size, LOG.len() as u64);
        assert!(read_log(&dir, "../notes.md", 10).is_err());
        assert!(read_log(&dir, "sub", 10).is_err());
        let head = read_head(&dir, "20260914_222751_1.txt").unwrap();
        assert!(matches!(parse_header(&head), HeaderRead::Gamelog(_)));
        // Only the bytes that existed when listed are read.
        let part = read_log(&dir, "20260914_222751_1.txt", 20).unwrap();
        assert_eq!(part.len(), 20);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn state_and_settings_round_trip_without_tokens() {
        let dir = std::env::temp_dir().join(format!("aa-desktop-gamelog-state-{}", Uuid::new_v4()));
        let id = Uuid::new_v4();
        let mut settings = BTreeMap::new();
        settings.insert(
            id,
            WatchSettings {
                enabled: true,
                folder: Some(dir.join("Gamelogs")),
                include_older: false,
            },
        );
        save_settings(&dir, &settings).unwrap();
        assert_eq!(load_settings(&dir), settings);

        let mut logs = ServerLogs::default();
        logs.record(
            "20260914_222751_1.txt",
            record(500, "created", Some("Example Pilot")),
        );
        logs.push_recent(RecentResult {
            file: "20260914_222751_1.txt".to_string(),
            character: Some("Example Pilot".to_string()),
            result: "created".to_string(),
            new_lines: Some(3),
            session_path: Some("/pilotstats/session/1/".to_string()),
            at: Utc::now(),
        });
        let mut state = BTreeMap::new();
        state.insert(id, logs);
        save_state(&dir, &state).unwrap();
        let loaded = load_state(&dir);
        assert_eq!(loaded[&id].files.len(), 1);
        assert_eq!(loaded[&id].recent.len(), 1);

        // A hand-edited file cannot smuggle a path in as a file name.
        let raw = fs::read_to_string(dir.join("gamelogs.json")).unwrap();
        fs::write(
            dir.join("gamelogs.json"),
            raw.replace("20260914_222751_1.txt", "../../evil.txt"),
        )
        .unwrap();
        let loaded = load_state(&dir);
        assert!(loaded[&id].files.is_empty());
        assert!(loaded[&id].recent.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn session_paths_are_plain_site_paths() {
        assert_eq!(
            session_path(Some("/pilotstats/session/12/")).as_deref(),
            Some("/pilotstats/session/12/")
        );
        for bad in [
            "//evil.example.com/x",
            "https://evil.example.com/",
            "/a?b",
            "/a b",
            "x",
        ] {
            assert_eq!(session_path(Some(bad)), None, "{bad}");
        }
        assert_eq!(session_path(None), None);
        assert_eq!(session_id(Some("/pilotstats/sessions/12/")), Some(12));
        assert_eq!(session_id(Some("/pilotstats/session/12/")), Some(12));
        assert_eq!(session_id(Some("/pilotstats/sessions/0/")), None);
        assert_eq!(session_id(Some("/pilotstats/fleets/12/")), None);
    }

    #[test]
    fn tracked_files_are_capped() {
        let mut logs = ServerLogs::default();
        for i in 0..(MAX_TRACKED_FILES + 10) {
            logs.record(&format!("{i:08}_000000.txt"), record(1, "created", None));
        }
        assert_eq!(logs.files.len(), MAX_TRACKED_FILES);
        for i in 0..(MAX_RECENT + 5) {
            logs.push_recent(RecentResult {
                file: format!("{i:08}_000000.txt"),
                character: None,
                result: "created".to_string(),
                new_lines: None,
                session_path: None,
                at: Utc::now(),
            });
        }
        assert_eq!(logs.recent.len(), MAX_RECENT);
    }
}
