//! The tray icon: Open, Pause uploads, Quit. A left click opens the window.

use aa_desktop_core::GamelogWatcher;
use std::sync::Arc;
use tauri::menu::{CheckMenuItem, Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, Runtime};

/// The tray's Pause item, so the panel's pause button can keep it in step.
pub struct PauseItem<R: Runtime>(pub CheckMenuItem<R>);
pub struct MuteItem<R: Runtime>(pub CheckMenuItem<R>);

pub fn sync_muted<R: Runtime>(app: &AppHandle<R>, muted: bool) {
    if let Some(item) = app.try_state::<MuteItem<R>>() {
        let _ = item.0.set_checked(muted);
    }
    if let Some(icon) = app.tray_by_id("main") {
        let _ = icon.set_tooltip(if muted {
            Some("AA Desktop (muted)")
        } else {
            Some("AA Desktop")
        });
    }
}

pub fn build<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open AA Desktop", true, None::<&str>)?;
    let muted = app
        .try_state::<Arc<crate::intel::IntelState>>()
        .map(|state| state.sound_muted())
        .unwrap_or(false);
    let mute = CheckMenuItem::with_id(app, "mute", "Mute alerts", true, muted, None::<&str>)?;
    let pause = CheckMenuItem::with_id(app, "pause", "Pause uploads", true, false, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit AA Desktop", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &mute, &pause, &quit])?;
    app.manage(PauseItem(pause.clone()));
    app.manage(MuteItem(mute.clone()));
    if muted {
        sync_muted(app, true);
    }
    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("AA Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id().as_ref() {
            "open" => show_main(app),
            "mute" => {
                let muted = mute.is_checked().unwrap_or(false);
                if let Some(state) = app.try_state::<Arc<crate::intel::IntelState>>() {
                    state.set_muted(muted);
                    let _ = app.emit("alert-sound", state.sound_prefs());
                }
                sync_muted(app, muted);
            }
            "pause" => {
                let paused = pause.is_checked().unwrap_or(false);
                if let Some(watcher) = app.try_state::<Arc<GamelogWatcher>>() {
                    watcher.set_paused(paused);
                }
            }
            "quit" => crate::exit::request_quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                show_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub fn show_main<R: Runtime>(app: &AppHandle<R>) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
