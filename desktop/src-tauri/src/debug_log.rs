//! Local debug log. Lines stay in the app log directory. Nothing is uploaded.
//!
//! A tracing subscriber writes a daily rolling file (seven files kept, and
//! files older than seven days are removed). The directory is also capped.
//! Every line is redacted before it is stored.

use aa_desktop_core::{probe_os_keychain, redact, App, GamelogWatcher, WatchReport};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::{Cursor, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use tauri::{State, WebviewWindow};
use tracing::field::{Field, Visit};
use tracing::{Event, Level, Subscriber};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use tracing_subscriber::layer::Context;
use tracing_subscriber::prelude::*;
use tracing_subscriber::Layer;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::clipboard;
use crate::intel::IntelState;

const MAX_DIR_BYTES: u64 = 8 * 1024 * 1024;
const RING_CAP: usize = 500;
const FILE_TAIL: usize = 1024 * 1024;
const RETENTION: Duration = Duration::from_secs(7 * 24 * 60 * 60);

static MAX_LEVEL: AtomicU8 = AtomicU8::new(3);
static LOG: OnceLock<Mutex<LogState>> = OnceLock::new();

struct LogState {
    dir: PathBuf,
    config_dir: PathBuf,
    file: Option<RollingFileAppender>,
    debug_mode: bool,
    overlay: bool,
    lines: std::collections::VecDeque<LogLine>,
    next_id: u64,
    writes: u32,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogLine {
    pub id: u64,
    pub at: String,
    pub level: String,
    pub module: String,
    pub message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugSettings {
    pub debug_mode: bool,
    pub level: String,
    pub overlay: bool,
    pub log_dir: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CopyResult {
    pub text: String,
    pub error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportResult {
    pub path: Option<String>,
    pub error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TestResult {
    pub ok: bool,
    pub detail: String,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedDebug {
    debug_mode: bool,
    level: String,
    overlay: bool,
}

struct MessageVisitor<'a> {
    message: &'a mut String,
}

impl Visit for MessageVisitor<'_> {
    fn record_str(&mut self, field: &Field, value: &str) {
        self.push(field.name(), value);
    }

    fn record_debug(&mut self, field: &Field, value: &dyn std::fmt::Debug) {
        self.push(field.name(), &format!("{value:?}"));
    }
}

impl MessageVisitor<'_> {
    fn push(&mut self, name: &str, value: &str) {
        if name == "message" {
            if !self.message.is_empty() {
                self.message.push(' ');
            }
            self.message.push_str(value);
            return;
        }
        self.message.push_str(&format!(" {name}={value}"));
    }
}

struct RingLayer;

impl<S> Layer<S> for RingLayer
where
    S: Subscriber,
{
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let mut message = String::new();
        event.record(&mut MessageVisitor {
            message: &mut message,
        });
        log_line(
            *event.metadata().level(),
            event.metadata().target(),
            &message,
        );
    }
}

pub fn init(log_dir: &Path, config_dir: &Path) {
    let _ = fs::create_dir_all(log_dir);
    sweep(log_dir);
    let saved = read_saved(&config_dir.join("debug.json"));
    let level = parse_level(&saved.level).unwrap_or(Level::INFO);
    MAX_LEVEL.store(rank(level), Ordering::Relaxed);
    let file = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("aa-desktop")
        .filename_suffix("log")
        .max_log_files(7)
        .build(log_dir)
        .ok();
    let _ = LOG.set(Mutex::new(LogState {
        dir: log_dir.to_path_buf(),
        config_dir: config_dir.to_path_buf(),
        file,
        debug_mode: saved.debug_mode,
        overlay: saved.overlay,
        lines: std::collections::VecDeque::new(),
        next_id: 1,
        writes: 0,
    }));
    let subscriber = tracing_subscriber::registry().with(RingLayer);
    if tracing::subscriber::set_global_default(subscriber).is_err() {
        eprintln!("debug log subscriber was already installed");
    }
    tracing::info!(target: "app", "debug log ready");
}

pub fn log_line(level: Level, module: &str, message: &str) -> u64 {
    if rank(level) > MAX_LEVEL.load(Ordering::Relaxed) {
        return 0;
    }
    let Some(slot) = LOG.get() else {
        return 0;
    };
    let mut state = slot.lock().unwrap_or_else(|err| err.into_inner());
    let line = LogLine {
        id: state.next_id,
        at: Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string(),
        level: level_name(level).to_string(),
        module: module.to_string(),
        message: redact(message),
    };
    state.next_id = state.next_id.saturating_add(1);
    let rendered = format!(
        "{} {} {} {}",
        line.at, line.level, line.module, line.message
    );
    state.writes = state.writes.wrapping_add(1);
    let dir = state.dir.clone();
    if state.writes % 32 == 1 {
        sweep(&dir);
    }
    if dir_bytes(&dir) < MAX_DIR_BYTES {
        if let Some(file) = state.file.as_mut() {
            let _ = writeln!(file, "{rendered}");
            let _ = file.flush();
        }
    }
    state.lines.push_back(line.clone());
    while state.lines.len() > RING_CAP {
        state.lines.pop_front();
    }
    line.id
}

fn rank(level: Level) -> u8 {
    match level {
        Level::ERROR => 1,
        Level::WARN => 2,
        Level::INFO => 3,
        Level::DEBUG => 4,
        Level::TRACE => 5,
    }
}

fn level_name(level: Level) -> &'static str {
    match level {
        Level::ERROR => "error",
        Level::WARN => "warn",
        Level::INFO => "info",
        Level::DEBUG => "debug",
        Level::TRACE => "trace",
    }
}

fn parse_level(text: &str) -> Option<Level> {
    match text.to_ascii_lowercase().as_str() {
        "error" => Some(Level::ERROR),
        "warn" | "warning" => Some(Level::WARN),
        "info" => Some(Level::INFO),
        "debug" => Some(Level::DEBUG),
        "trace" => Some(Level::TRACE),
        _ => None,
    }
}

fn read_saved(path: &Path) -> SavedDebug {
    let Ok(text) = fs::read_to_string(path) else {
        return SavedDebug {
            debug_mode: false,
            level: "info".to_string(),
            overlay: false,
        };
    };
    serde_json::from_str(&text).unwrap_or(SavedDebug {
        debug_mode: false,
        level: "info".to_string(),
        overlay: false,
    })
}

fn write_saved(state: &LogState) {
    let saved = SavedDebug {
        debug_mode: state.debug_mode,
        level: level_name(level_from_rank(MAX_LEVEL.load(Ordering::Relaxed))).to_string(),
        overlay: state.overlay,
    };
    if let Ok(bytes) = serde_json::to_vec_pretty(&saved) {
        let _ = fs::create_dir_all(&state.config_dir);
        let _ = fs::write(state.config_dir.join("debug.json"), bytes);
    }
}

fn level_from_rank(rank: u8) -> Level {
    match rank {
        1 => Level::ERROR,
        2 => Level::WARN,
        4 => Level::DEBUG,
        5 => Level::TRACE,
        _ => Level::INFO,
    }
}

fn sweep(dir: &Path) {
    let Some(cutoff) = SystemTime::now().checked_sub(RETENTION) else {
        return;
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if !name.starts_with("aa-desktop") {
            continue;
        }
        let Ok(modified) = entry.metadata().and_then(|meta| meta.modified()) else {
            continue;
        };
        if modified < cutoff {
            let _ = fs::remove_file(entry.path());
        }
    }
}

fn dir_bytes(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("aa-desktop")
        })
        .filter_map(|entry| entry.metadata().ok())
        .map(|meta| meta.len())
        .sum()
}

fn settings_of(state: &LogState) -> DebugSettings {
    DebugSettings {
        debug_mode: state.debug_mode,
        level: level_name(level_from_rank(MAX_LEVEL.load(Ordering::Relaxed))).to_string(),
        overlay: state.overlay,
        log_dir: state.dir.display().to_string(),
    }
}

fn lock() -> Option<std::sync::MutexGuard<'static, LogState>> {
    LOG.get()
        .map(|slot| slot.lock().unwrap_or_else(|err| err.into_inner()))
}

#[tauri::command]
pub fn debug_settings() -> DebugSettings {
    lock()
        .as_ref()
        .map(|state| settings_of(state))
        .unwrap_or(DebugSettings {
            debug_mode: false,
            level: "info".to_string(),
            overlay: false,
            log_dir: String::new(),
        })
}

#[tauri::command]
pub fn debug_set(debug_mode: bool, level: String, overlay: bool) -> DebugSettings {
    let parsed = parse_level(&level).unwrap_or(Level::INFO);
    MAX_LEVEL.store(rank(parsed), Ordering::Relaxed);
    if let Some(mut state) = lock() {
        state.debug_mode = debug_mode;
        state.overlay = overlay;
        write_saved(&state);
        let view = settings_of(&state);
        drop(state);
        log_line(
            Level::INFO,
            "debug",
            &format!(
                "debug mode {} level {} overlay {}",
                view.debug_mode, view.level, view.overlay
            ),
        );
        return view;
    }
    DebugSettings {
        debug_mode,
        level: level_name(parsed).to_string(),
        overlay,
        log_dir: String::new(),
    }
}

#[tauri::command]
pub fn debug_log(level: String, module: String, message: String) -> u64 {
    let parsed = parse_level(&level).unwrap_or(Level::INFO);
    let module = sanitize_module(&module);
    log_line(parsed, &module, &message)
}

#[tauri::command]
pub fn debug_tail() -> Vec<LogLine> {
    lock()
        .map(|state| state.lines.iter().cloned().collect())
        .unwrap_or_default()
}

#[tauri::command]
pub fn debug_open_logs() -> Result<(), crate::intel::CmdError> {
    let dir = lock()
        .map(|state| state.dir.clone())
        .ok_or_else(|| crate::intel::CmdError {
            message: "the debug log is not ready".to_string(),
        })?;
    let _ = fs::create_dir_all(&dir);
    open::that(&dir).map_err(|err| crate::intel::CmdError {
        message: err.to_string(),
    })
}

#[tauri::command]
pub fn debug_copy(
    renderer: String,
    gpu: String,
    core: State<'_, std::sync::Arc<App>>,
    intel: State<'_, std::sync::Arc<IntelState>>,
    watcher: State<'_, std::sync::Arc<GamelogWatcher>>,
) -> CopyResult {
    let text = bundle_text(&renderer, &gpu, &**core, &**intel, &**watcher);
    match clipboard::write_text(&text) {
        Ok(()) => CopyResult { text, error: None },
        Err(error) => CopyResult {
            text,
            error: Some(error),
        },
    }
}

#[tauri::command]
pub async fn debug_export(
    window: WebviewWindow,
    renderer: String,
    gpu: String,
    core: State<'_, std::sync::Arc<App>>,
    intel: State<'_, std::sync::Arc<IntelState>>,
    watcher: State<'_, std::sync::Arc<GamelogWatcher>>,
) -> Result<ExportResult, crate::intel::CmdError> {
    let files = bundle_files(&renderer, &gpu, &**core, &**intel, &**watcher);
    let bytes = match zip_files(&files) {
        Ok(bytes) => bytes,
        Err(error) => {
            return Ok(ExportResult {
                path: None,
                error: Some(error),
            })
        }
    };
    let picked = rfd::AsyncFileDialog::new()
        .set_title("Export debug bundle")
        .set_file_name("aa-desktop-debug.zip")
        .add_filter("Zip", &["zip"])
        .set_parent(&window)
        .save_file()
        .await;
    let Some(picked) = picked else {
        return Ok(ExportResult {
            path: None,
            error: Some("export cancelled".to_string()),
        });
    };
    let mut path = picked.path().to_path_buf();
    if path.extension().is_none() {
        path.set_extension("zip");
    }
    Ok(match fs::write(&path, bytes) {
        Ok(()) => ExportResult {
            path: Some(path.display().to_string()),
            error: None,
        },
        Err(error) => ExportResult {
            path: None,
            error: Some(error.to_string()),
        },
    })
}

#[tauri::command]
pub async fn debug_test(
    name: String,
    core: State<'_, std::sync::Arc<App>>,
    intel: State<'_, std::sync::Arc<IntelState>>,
    watcher: State<'_, std::sync::Arc<GamelogWatcher>>,
) -> Result<TestResult, crate::intel::CmdError> {
    let result = match name.as_str() {
        "clipboard" => test_clipboard(),
        "analyze" => test_analyze(),
        "notifications" => test_notify(),
        "esi" => match core.probe_esi().await {
            Ok(detail) => pass(detail),
            Err(error) => fail(error.to_string()),
        },
        "auth" => match core.probe_active_origin().await {
            Ok(detail) => pass(detail),
            Err(error) => fail(error.to_string()),
        },
        "keyring" => match probe_os_keychain() {
            Ok(()) => pass("the OS keychain answered".to_string()),
            Err(error) => fail(error.to_string()),
        },
        "watcher" => test_watcher(&**intel, &**watcher, core.active_server()),
        _ => fail(format!("unknown self-test {name}")),
    };
    let outcome = if result.ok { "pass" } else { "fail" };
    log_line(
        if result.ok { Level::INFO } else { Level::ERROR },
        "debug",
        &format!("self-test {name} {outcome}: {}", result.detail),
    );
    Ok(result)
}

fn pass(detail: String) -> TestResult {
    TestResult { ok: true, detail }
}

fn fail(detail: String) -> TestResult {
    TestResult { ok: false, detail }
}

fn test_clipboard() -> TestResult {
    match clipboard::read_text() {
        Ok(text) if text.trim().is_empty() => pass("the clipboard is empty".to_string()),
        Ok(_) => pass("clipboard read succeeded".to_string()),
        Err(error) => fail(error),
    }
}

fn test_analyze() -> TestResult {
    let sample = "123\tRifter\tFrigate\t1 km\n";
    match crate::scan::view_of(sample) {
        crate::scan::ScanView::Dscan { report } => pass(format!("parsed {}", report.summary)),
        other => fail(format!("expected a d-scan, got {other:?}")),
    }
}

fn test_notify() -> TestResult {
    match notify_rust::Notification::new()
        .summary("AA Desktop")
        .body("Debug self-test")
        .show()
    {
        Ok(_) => pass("notification shown".to_string()),
        Err(error) => fail(error.to_string()),
    }
}

fn test_watcher(
    intel: &IntelState,
    watcher: &GamelogWatcher,
    server: Option<uuid::Uuid>,
) -> TestResult {
    let report = intel.hub().watch_report();
    let text = format_watch(&report, &gamelog_text(watcher, server));
    if report.errors > 0 {
        fail(text)
    } else {
        pass(text)
    }
}

fn sanitize_module(module: &str) -> String {
    let cleaned: String = module
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '.' | ':' | '-'))
        .take(64)
        .collect();
    if cleaned.is_empty() {
        "client".to_string()
    } else {
        cleaned
    }
}

fn bundle_text(
    renderer: &str,
    gpu: &str,
    core: &App,
    intel: &IntelState,
    watcher: &GamelogWatcher,
) -> String {
    bundle_files(renderer, gpu, core, intel, watcher)
        .into_iter()
        .map(|(name, body)| format!("## {name}\n{body}\n"))
        .collect()
}

fn bundle_files(
    renderer: &str,
    gpu: &str,
    core: &App,
    intel: &IntelState,
    watcher: &GamelogWatcher,
) -> Vec<(String, String)> {
    let report = intel.hub().watch_report();
    let gamelog = gamelog_text(watcher, core.active_server());
    let (dir, config, lines) = lock()
        .map(|state| {
            (
                state.dir.clone(),
                state.config_dir.clone(),
                state
                    .lines
                    .iter()
                    .rev()
                    .take(80)
                    .cloned()
                    .collect::<Vec<_>>(),
            )
        })
        .unwrap_or_else(|| (PathBuf::new(), PathBuf::new(), Vec::new()));
    let mut recent = String::new();
    for line in lines.iter().rev() {
        recent.push_str(&format!(
            "{} {} {} {}\n",
            line.at, line.level, line.module, line.message
        ));
    }
    let mut files = vec![
        (
            "version.txt".to_string(),
            redact(&format!("aa-desktop {}\n", env!("CARGO_PKG_VERSION"))),
        ),
        (
            "environment.txt".to_string(),
            redact(&environment(renderer, gpu)),
        ),
        (
            "renderer.txt".to_string(),
            redact(&format!(
                "renderer: {}\ngpu: {}\n",
                clip_field(renderer),
                clip_field(gpu)
            )),
        ),
        (
            "capabilities.txt".to_string(),
            redact(&format!(
                "main\n{}\n\nhud\n{}\n",
                include_str!("../capabilities/main.json"),
                include_str!("../capabilities/hud.json")
            )),
        ),
        (
            "watcher.txt".to_string(),
            redact(&format_watch(&report, &gamelog)),
        ),
        ("diagnostics.txt".to_string(), redact(&core.diagnostics())),
        ("recent.txt".to_string(), redact(&recent)),
    ];
    files.extend(config_files(&config));
    files.extend(log_texts(&dir));
    files
}

fn environment(renderer: &str, gpu: &str) -> String {
    format!(
        "app: {}\nos: {}\narch: {}\nfamily: {}\nrenderer: {}\ngpu: {}\nwebview: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        std::env::consts::FAMILY,
        clip_field(renderer),
        clip_field(gpu),
        webview_version(),
    )
}

fn clip_field(value: &str) -> String {
    value
        .chars()
        .filter(|ch| *ch != '\n' && *ch != '\r')
        .take(200)
        .collect()
}

fn webview_version() -> String {
    #[cfg(windows)]
    {
        match std::process::Command::new("reg")
            .args([
                "query",
                r"HKLM\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}",
                "/v",
                "pv",
            ])
            .output()
        {
            Ok(output) => {
                let text = String::from_utf8_lossy(&output.stdout);
                let text = text.trim();
                if text.is_empty() {
                    format!(
                        "WebView2 version unavailable: {}",
                        String::from_utf8_lossy(&output.stderr).trim()
                    )
                } else {
                    text.to_string()
                }
            }
            Err(error) => format!("WebView2 version unavailable: {error}"),
        }
    }
    #[cfg(not(windows))]
    {
        format!("not WebView2 ({})", std::env::consts::OS)
    }
}

fn format_watch(report: &WatchReport, gamelog: &str) -> String {
    format!(
        "watching: {}\nfolder: {}\nwatched dirs:\n{}\nchannels: {}\nparsed lines: {}\nerrors: {}\n{}\n{}",
        report.watching,
        report.folder.as_deref().unwrap_or(""),
        if report.watched_dirs.is_empty() {
            "(none)".to_string()
        } else {
            report.watched_dirs.join("\n")
        },
        report.channels,
        report.parsed_lines,
        report.errors,
        report.detail,
        gamelog,
    )
}

fn gamelog_text(watcher: &GamelogWatcher, server: Option<uuid::Uuid>) -> String {
    let Some(id) = server else {
        return "gamelog watcher: no auth server selected\n".to_string();
    };
    match serde_json::to_string(&watcher.view(id)) {
        Ok(json) => format!("gamelog watcher: {}\n", redact(&json)),
        Err(error) => format!("gamelog watcher: {error}\n"),
    }
}

fn config_files(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let name = path
            .file_name()
            .map(|value| value.to_string_lossy().to_string())
            .unwrap_or_else(|| "config.json".to_string());
        if entry
            .metadata()
            .ok()
            .is_some_and(|meta| meta.len() > FILE_TAIL as u64)
        {
            out.push((
                format!("config/{name}"),
                "[skipped large file]\n".to_string(),
            ));
            continue;
        }
        match fs::read_to_string(&path) {
            Ok(text) => out.push((format!("config/{name}"), redact(&text))),
            Err(error) => out.push((format!("config/{name}.error"), redact(&error.to_string()))),
        }
    }
    out
}

fn log_texts(dir: &Path) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !name.starts_with("aa-desktop") {
            continue;
        }
        let Ok(bytes) = fs::read(entry.path()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let tail = tail_str(&text, FILE_TAIL);
        out.push((format!("logs/{name}"), redact(tail)));
    }
    out
}

fn tail_str(text: &str, max: usize) -> &str {
    if text.len() <= max {
        return text;
    }
    let mut cut = text.len() - max;
    while cut < text.len() && !text.is_char_boundary(cut) {
        cut += 1;
    }
    &text[cut..]
}

fn zip_files(files: &[(String, String)]) -> Result<Vec<u8>, String> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    for (name, body) in files {
        zip.start_file(name, options)
            .map_err(|error| error.to_string())?;
        zip.write_all(body.as_bytes())
            .map_err(|error| error.to_string())?;
    }
    let cursor = zip.finish().map_err(|error| error.to_string())?;
    Ok(cursor.into_inner())
}
