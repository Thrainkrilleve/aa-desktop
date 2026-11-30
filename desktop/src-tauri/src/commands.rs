use crate::tray::PauseItem;
use crate::updates::{self, UpdateView};
use aa_desktop_core::{
    site_page, App, CoreError, GamelogWatcher, LauncherLinkView, ModuleView, PilotstatsCall,
    PilotstatsReply, RuntimeConfig, ServerPreview, ServerView, SessionView, WatchView,
};
use serde::Serialize;
use std::sync::Arc;
use tauri::{AppHandle, State, Wry};
use tauri_plugin_autostart::ManagerExt;
use uuid::Uuid;

type Core<'a> = State<'a, Arc<App>>;
type Watcher<'a> = State<'a, Arc<GamelogWatcher>>;

const PILOTSTATS: &str = "pilotstats";

#[derive(Debug, Serialize)]
pub struct CmdError {
    pub message: String,
}

impl From<CoreError> for CmdError {
    fn from(error: CoreError) -> Self {
        Self {
            message: error.to_string(),
        }
    }
}

fn cmd_error(message: &str) -> CmdError {
    CmdError {
        message: message.to_string(),
    }
}

fn parse_id(value: &str) -> Result<Uuid, CmdError> {
    Uuid::parse_str(value).map_err(|_| cmd_error("that server id is not valid"))
}

fn open_browser(url: &url::Url) -> Result<(), CoreError> {
    open::that(url.as_str())
        .map_err(|_| CoreError::msg("could not open the system browser for sign-in"))
}

fn active(state: &Core<'_>) -> Result<Uuid, CmdError> {
    state
        .active_server()
        .ok_or_else(|| cmd_error("add an Alliance Auth server first"))
}

#[tauri::command]
pub fn list_servers(state: Core<'_>) -> Vec<ServerView> {
    state.list_servers()
}

#[tauri::command]
pub async fn preview_server(state: Core<'_>, url: String) -> Result<ServerPreview, CmdError> {
    state.preview_server(&url).await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn add_server(
    state: Core<'_>,
    watcher: Watcher<'_>,
    name: String,
    url: String,
) -> Result<ServerView, CmdError> {
    let view = state.add_server(&name, &url).await?;
    watcher.wake();
    Ok(view)
}

#[tauri::command]
pub fn rename_server(state: Core<'_>, id: String, name: String) -> Result<ServerView, CmdError> {
    state
        .rename_server(parse_id(&id)?, &name)
        .map_err(CmdError::from)
}

#[tauri::command]
pub fn remove_server(state: Core<'_>, watcher: Watcher<'_>, id: String) -> Result<(), CmdError> {
    let id = parse_id(&id)?;
    state.remove_server(id)?;
    watcher.forget(id)?;
    Ok(())
}

#[tauri::command]
pub async fn select_server(state: Core<'_>, id: String) -> Result<SessionView, CmdError> {
    state
        .select_server(parse_id(&id)?)
        .await
        .map_err(CmdError::from)
}

#[tauri::command]
pub fn runtime_config(state: Core<'_>) -> RuntimeConfig {
    state.runtime_config()
}

#[tauri::command]
pub fn set_allow_http_localhost(state: Core<'_>, enabled: bool) -> Result<RuntimeConfig, CmdError> {
    state
        .set_allow_http_localhost(enabled)
        .map_err(CmdError::from)
}

#[tauri::command]
pub async fn session(state: Core<'_>) -> Result<SessionView, CmdError> {
    state.session().await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn sign_in(state: Core<'_>, watcher: Watcher<'_>) -> Result<SessionView, CmdError> {
    let view = state.sign_in(open_browser).await?;
    watcher.wake();
    Ok(view)
}

#[tauri::command]
pub async fn sign_out(state: Core<'_>) -> Result<SessionView, CmdError> {
    state.sign_out().await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn launcher(state: Core<'_>) -> Result<Vec<LauncherLinkView>, CmdError> {
    state.launcher().await.map_err(CmdError::from)
}

/// Open Alliance Auth's admin site for the active server, in the system browser.
/// The path is fixed; the window cannot choose a URL.
#[tauri::command]
pub fn open_admin(state: Core<'_>) -> Result<(), CmdError> {
    let url = state.site_url(aa_desktop_core::ADMIN_PATH)?;
    open::that(url.as_str()).map_err(|_| CoreError::msg("could not open the system browser"))?;
    Ok(())
}

#[tauri::command]
pub fn open_link(state: Core<'_>, id: String) -> Result<(), CmdError> {
    let url = state.link_target(&id)?;
    open::that(url.as_str()).map_err(|_| CoreError::msg("could not open the system browser"))?;
    Ok(())
}

#[tauri::command]
pub fn diagnostics(state: Core<'_>) -> String {
    state.diagnostics()
}

/// Modules the active server offers this user.
#[tauri::command]
pub async fn modules(state: Core<'_>) -> Result<Vec<ModuleView>, CmdError> {
    state.modules().await.map_err(CmdError::from)
}

#[tauri::command]
pub fn pilotstats_view(state: Core<'_>, watcher: Watcher<'_>) -> Result<WatchView, CmdError> {
    Ok(watcher.view(active(&state)?))
}

/// The panel's "Upload my combat logs automatically" switch. Turning it on
/// the first time turns the Pilot Stats module on, which opens the browser to
/// approve the `desktop.pilotstats.upload` scope.
#[tauri::command]
pub async fn pilotstats_set_auto(
    state: Core<'_>,
    watcher: Watcher<'_>,
    enabled: bool,
) -> Result<WatchView, CmdError> {
    let profile = active(&state)?;
    if !enabled {
        return Ok(watcher.set_enabled(profile, false)?);
    }
    let ready = state
        .modules()
        .await?
        .iter()
        .any(|module| module.id == PILOTSTATS && module.enabled && module.fully_granted());
    if !ready {
        state.enable_module(PILOTSTATS, open_browser).await?;
    }
    Ok(watcher.set_enabled(profile, true)?)
}

/// Pick the Gamelogs folder in the OS dialog. The dialog runs here, in Rust;
/// the webview never receives a file API.
#[tauri::command]
pub async fn pilotstats_choose_folder(
    window: tauri::WebviewWindow,
    state: Core<'_>,
    watcher: Watcher<'_>,
) -> Result<WatchView, CmdError> {
    let profile = active(&state)?;
    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title("Choose your EVE Gamelogs folder")
        .set_parent(&window);
    if let Some(current) = watcher.view(profile).folder {
        dialog = dialog.set_directory(current);
    }
    match dialog.pick_folder().await {
        Some(folder) => Ok(watcher.set_folder(profile, Some(folder.path().to_path_buf()))?),
        None => Ok(watcher.view(profile)),
    }
}

#[tauri::command]
pub fn pilotstats_default_folder(
    state: Core<'_>,
    watcher: Watcher<'_>,
) -> Result<WatchView, CmdError> {
    Ok(watcher.set_folder(active(&state)?, None)?)
}

#[tauri::command]
pub fn pilotstats_set_include_older(
    state: Core<'_>,
    watcher: Watcher<'_>,
    include: bool,
) -> Result<WatchView, CmdError> {
    Ok(watcher.set_include_older(active(&state)?, include)?)
}

#[tauri::command]
pub fn pilotstats_set_paused(
    state: Core<'_>,
    watcher: Watcher<'_>,
    pause: State<'_, PauseItem<Wry>>,
    paused: bool,
) -> Result<WatchView, CmdError> {
    watcher.set_paused(paused);
    let _ = pause.0.set_checked(paused);
    Ok(watcher.view(active(&state)?))
}

/// Open a session page from the recent-results list. Only paths the watcher
/// got back from Pilot Stats for this server are accepted.
#[tauri::command]
pub fn pilotstats_open_session(
    state: Core<'_>,
    watcher: Watcher<'_>,
    path: String,
) -> Result<(), CmdError> {
    let known = watcher
        .view(active(&state)?)
        .recent
        .iter()
        .any(|result| result.session_path.as_deref() == Some(path.as_str()));
    if !known {
        return Err(cmd_error("that session is not in the recent list"));
    }
    let url = state.site_url(&path)?;
    open::that(url.as_str()).map_err(|_| CoreError::msg("could not open the system browser"))?;
    Ok(())
}

/// One Pilot Stats JSON call. The operation is a fixed enum, not a URL.
#[tauri::command]
pub async fn pilotstats_call(
    state: Core<'_>,
    call: PilotstatsCall,
) -> Result<PilotstatsReply, CmdError> {
    Ok(aa_desktop_core::pilotstats_call(&state, call).await)
}

/// Ask the browser to grant `desktop.pilotstats.read` along with upload.
#[tauri::command]
pub async fn pilotstats_enable_read(state: Core<'_>) -> Result<Vec<ModuleView>, CmdError> {
    state
        .enable_module(PILOTSTATS, open_browser)
        .await
        .map_err(CmdError::from)
}

/// Open Status, wallet connect, or fleet-boss ESI in the system browser.
/// The path is one of three fixed site paths.
#[tauri::command]
pub fn pilotstats_open_page(state: Core<'_>, page: String) -> Result<(), CmdError> {
    let path =
        site_page(&page).ok_or_else(|| cmd_error("that page is not a Pilot Stats browser hop"))?;
    let url = state.site_url(path)?;
    open::that(url.as_str()).map_err(|_| CoreError::msg("could not open the system browser"))?;
    Ok(())
}

/// One scan that re-uploads logs stored under an older parser.
#[tauri::command]
pub async fn pilotstats_resync(
    state: Core<'_>,
    watcher: Watcher<'_>,
) -> Result<WatchView, CmdError> {
    let profile = active(&state)?;
    watcher.request_resync(profile);
    let _ = watcher.scan_once(profile).await;
    Ok(watcher.view(profile))
}

#[tauri::command]
pub fn autostart_enabled(app: AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// "Start with Windows" (or the OS login items). Off unless the user turns
/// it on. The OS starts the app with `--background`, so it opens in the tray.
#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, CmdError> {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    result.map_err(|_| cmd_error("the start-up setting could not be changed"))?;
    Ok(manager.is_enabled().unwrap_or(enabled))
}

#[tauri::command]
pub fn update_status(app: AppHandle) -> UpdateView {
    updates::view(&app)
}

#[tauri::command]
pub async fn update_check(app: AppHandle) -> UpdateView {
    updates::check(&app, true).await
}

/// Installs the update the last check found, after the user clicked Install.
/// On success the app restarts and this never returns.
#[tauri::command]
pub async fn update_install(app: AppHandle) -> Result<(), CmdError> {
    updates::install(&app)
        .await
        .map_err(|message| CmdError { message })
}
