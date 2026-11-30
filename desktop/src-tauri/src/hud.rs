//! The compact always-on-top strip. It is a second window of this app, not
//! a web page. Closing the main window closes it so it cannot be left behind.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudPayload {
    pub alt: String,
    pub system: String,
    pub security: f32,
    pub region: String,
    pub hostile_jumps: Option<u16>,
    pub hostile_text: String,
    pub next_hop: String,
}

pub fn open_hud(app: &AppHandle, config_dir: &std::path::Path) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("hud") {
        let _ = window.show();
        let _ = window.set_focus();
        return Ok(());
    }
    let mut builder =
        WebviewWindowBuilder::new(app, "hud", WebviewUrl::App("index.html?fly=1".into()))
            .title("Fly HUD")
            .inner_size(420.0, 56.0)
            .min_inner_size(420.0, 56.0)
            .max_inner_size(420.0, 56.0)
            .decorations(false)
            .always_on_top(true)
            .transparent(true)
            .resizable(false)
            .skip_taskbar(true)
            .shadow(false)
            .focused(true);
    if let Some((x, y)) = read_position(config_dir) {
        builder = builder.position(x, y);
    }
    builder.build().map_err(|error| error.to_string())?;
    Ok(())
}

pub fn close_hud(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("hud") {
        let _ = window.close();
    }
}

pub fn remember_position(config_dir: &std::path::Path, x: f64, y: f64) {
    let _ = fs::create_dir_all(config_dir);
    let path = position_path(config_dir);
    let _ = fs::write(path, format!("{{\"x\":{x},\"y\":{y}}}"));
}

fn read_position(config_dir: &std::path::Path) -> Option<(f64, f64)> {
    let bytes = fs::read(position_path(config_dir)).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).ok()?;
    let x = value.get("x")?.as_f64()?;
    let y = value.get("y")?.as_f64()?;
    Some((x, y))
}

fn position_path(config_dir: &std::path::Path) -> PathBuf {
    config_dir.join("hud-position.json")
}

#[tauri::command]
pub fn hud_set_open(
    app: AppHandle,
    config: State<'_, StateConfig>,
    open: bool,
) -> Result<bool, crate::intel::CmdError> {
    if open {
        open_hud(&app, &config.0).map_err(|message| crate::intel::CmdError { message })?;
    } else {
        close_hud(&app);
        let _ = app.emit("hud-closed", ());
    }
    Ok(open)
}

#[tauri::command]
pub fn hud_focus_main(app: AppHandle) -> Result<(), crate::intel::CmdError> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn hud_dismiss(app: AppHandle) -> Result<(), crate::intel::CmdError> {
    close_hud(&app);
    let _ = app.emit("hud-closed", ());
    Ok(())
}

#[tauri::command]
pub fn hud_publish(app: AppHandle, view: HudPayload) -> Result<(), crate::intel::CmdError> {
    let _ = app.emit("hud-state", &view);
    Ok(())
}

pub struct StateConfig(pub PathBuf);
