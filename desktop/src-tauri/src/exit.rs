//! How the process stops.
//!
//! `app.exit` asks every window to close. The main window used to cancel that
//! close and hide, so tray Quit and the taskbar Close never finished and the
//! process stayed up. `QUITTING` is set first so those handlers let the
//! windows go. A fallback `process::exit` runs if the event loop is still
//! alive after two seconds.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tauri::{AppHandle, Manager, Runtime};

static QUITTING: AtomicBool = AtomicBool::new(false);

pub fn is_quitting() -> bool {
    QUITTING.load(Ordering::SeqCst)
}

/// Quit when the pilot asked to leave, or when close-to-tray is off.
pub fn close_should_quit(close_to_tray: bool, quitting: bool) -> bool {
    quitting || !close_to_tray
}

pub fn request_quit<R: Runtime>(app: &AppHandle<R>) {
    if QUITTING.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::scan::stop_watch();
    if let Some(watcher) = app.try_state::<std::sync::Arc<aa_desktop_core::GamelogWatcher>>() {
        watcher.request_stop();
    }
    if let Some(window) = app.get_webview_window("hud") {
        let _ = window.destroy();
    }
    app.exit(0);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_secs(2));
        std::process::exit(0);
    });
}

#[cfg(test)]
mod tests {
    use super::close_should_quit;

    #[test]
    fn quit_is_the_default_and_a_quit_in_progress_is_never_cancelled() {
        assert!(close_should_quit(false, false));
        assert!(!close_should_quit(true, false));
        assert!(close_should_quit(true, true));
    }
}
