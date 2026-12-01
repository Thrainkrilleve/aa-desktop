//! Clipboard scans. Parsing stays in the core. The clipboard is read only
//! while the user has turned the watch on, and the raw text is not logged.

use aa_desktop_core::{
    assemble_pilots, classify, interpret_affiliation, interpret_ids, interpret_names,
    limited_message, parse_dscan, parse_local, post_public, zkill_entity_url, DscanReport,
    PilotAffiliation, ScanKind, AFFILIATION_URL, IDS_URL, NAMES_URL,
};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::{AppHandle, Emitter, State};

use crate::clipboard;

use crate::intel::IntelState;

static WATCHING: AtomicBool = AtomicBool::new(false);
static WATCH_THREAD: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum ScanView {
    Dscan { report: DscanReport },
    Local { names: Vec<String> },
    Unknown,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalView {
    pub pilots: Vec<PilotAffiliation>,
    pub error: Option<String>,
}

pub fn view_of(text: &str) -> ScanView {
    match classify(text) {
        ScanKind::Dscan => ScanView::Dscan {
            report: parse_dscan(text),
        },
        ScanKind::Local => ScanView::Local {
            names: parse_local(text),
        },
        ScanKind::Unknown => ScanView::Unknown,
    }
}

#[tauri::command]
pub fn scan_parse(text: String) -> ScanView {
    view_of(&text)
}

/// One clipboard read for the Paste button. The text is not logged.
#[tauri::command]
pub fn scan_read_clipboard() -> Result<String, crate::intel::CmdError> {
    clipboard::read_text().map_err(|message| crate::intel::CmdError { message })
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchToggle {
    pub enabled: bool,
    pub error: Option<String>,
}

pub fn stop_watch() {
    WATCHING.store(false, Ordering::SeqCst);
}

#[tauri::command]
pub fn scan_watch(app: AppHandle, enabled: bool) -> WatchToggle {
    if !enabled {
        WATCHING.store(false, Ordering::SeqCst);
        return WatchToggle {
            enabled: false,
            error: None,
        };
    }
    if let Err(error) = clipboard::read_text() {
        WATCHING.store(false, Ordering::SeqCst);
        crate::debug_log::log_line(tracing::Level::ERROR, "scan", &error);
        return WatchToggle {
            enabled: false,
            error: Some(error),
        };
    }
    WATCHING.store(true, Ordering::SeqCst);
    spawn_watch(app);
    WatchToggle {
        enabled: true,
        error: None,
    }
}

#[tauri::command]
pub async fn scan_resolve(
    state: State<'_, Arc<IntelState>>,
    names: Vec<String>,
) -> Result<LocalView, crate::intel::CmdError> {
    let names: Vec<String> = names.into_iter().take(100).collect();
    let terms: Vec<String> = state
        .hub()
        .ticker()
        .into_iter()
        .filter(|row| !row.clear)
        .map(|row| row.detail)
        .collect();
    if names.is_empty() {
        return Ok(LocalView {
            pilots: Vec::new(),
            error: None,
        });
    }
    let ids_body = match post_public(IDS_URL, &serde_json::json!(names)).await {
        Ok(body) => body,
        Err(status) => {
            return Ok(unresolved(&names, limited_message(status)));
        }
    };
    let ids = interpret_ids(&ids_body).unwrap_or_default();
    let character_ids: Vec<i64> = ids.iter().map(|(_, id)| *id).collect();
    if character_ids.is_empty() {
        return Ok(LocalView {
            pilots: assemble_pilots(&names, &[], &[], &[], &terms),
            error: None,
        });
    }
    let affiliation = match post_public(AFFILIATION_URL, &serde_json::json!(character_ids)).await {
        Ok(body) => interpret_affiliation(&body).unwrap_or_default(),
        Err(status) => {
            return Ok(LocalView {
                pilots: assemble_pilots(&names, &ids, &[], &[], &terms),
                error: limited_message(status).map(str::to_string),
            });
        }
    };
    let mut id_list = Vec::new();
    for (_, corporation, alliance) in &affiliation {
        id_list.push(*corporation);
        if let Some(alliance) = alliance {
            id_list.push(*alliance);
        }
    }
    let resolved = match post_public(NAMES_URL, &serde_json::json!(id_list)).await {
        Ok(body) => interpret_names(&body).unwrap_or_default(),
        Err(status) => {
            return Ok(LocalView {
                pilots: assemble_pilots(&names, &ids, &affiliation, &[], &terms),
                error: limited_message(status).map(str::to_string),
            });
        }
    };
    Ok(LocalView {
        pilots: assemble_pilots(&names, &ids, &affiliation, &resolved, &terms),
        error: None,
    })
}

#[tauri::command]
pub fn scan_open(kind: String, id: i64) -> Result<(), crate::intel::CmdError> {
    let Some(url) = zkill_entity_url(&kind, id) else {
        return Err(crate::intel::CmdError {
            message: "that zKillboard page is not available".to_string(),
        });
    };
    open::that(url).map_err(|_| crate::intel::CmdError {
        message: "could not open the system browser".to_string(),
    })
}

fn unresolved(names: &[String], message: Option<&str>) -> LocalView {
    LocalView {
        pilots: assemble_pilots(names, &[], &[], &[], &[]),
        error: message.map(str::to_string),
    }
}

fn spawn_watch(app: AppHandle) {
    if WATCH_THREAD
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    std::thread::spawn(move || {
        let mut previous = String::new();
        let mut primed = false;
        let mut last_error = String::new();
        while WATCHING.load(Ordering::SeqCst) {
            match clipboard::read_text() {
                Ok(text) => {
                    last_error.clear();
                    if !primed {
                        previous = text;
                        primed = true;
                    } else if text != previous && text.len() <= 200_000 {
                        previous = text.clone();
                        if !matches!(view_of(&text), ScanView::Unknown) {
                            let _ = app.emit("scan-capture", &view_of(&text));
                        }
                    }
                }
                Err(error) => {
                    if error != last_error {
                        last_error.clone_from(&error);
                        crate::debug_log::log_line(tracing::Level::ERROR, "scan", &error);
                        let _ = app.emit("scan-fault", &error);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(700));
        }
        WATCH_THREAD.store(false, Ordering::SeqCst);
        if WATCHING.load(Ordering::SeqCst) {
            spawn_watch(app);
        }
    });
}
