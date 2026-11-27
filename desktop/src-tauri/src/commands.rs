use aa_desktop_core::{
    App, CoreError, LauncherLinkView, RuntimeConfig, ServerPreview, ServerView, SessionView,
};
use serde::Serialize;
use tauri::State;
use uuid::Uuid;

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

fn parse_id(value: &str) -> Result<Uuid, CmdError> {
    Uuid::parse_str(value).map_err(|_| CmdError {
        message: "that server id is not valid".to_string(),
    })
}

#[tauri::command]
pub fn list_servers(state: State<'_, App>) -> Vec<ServerView> {
    state.list_servers()
}

#[tauri::command]
pub async fn preview_server(state: State<'_, App>, url: String) -> Result<ServerPreview, CmdError> {
    state.preview_server(&url).await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn add_server(
    state: State<'_, App>,
    name: String,
    url: String,
) -> Result<ServerView, CmdError> {
    state.add_server(&name, &url).await.map_err(CmdError::from)
}

#[tauri::command]
pub fn remove_server(state: State<'_, App>, id: String) -> Result<(), CmdError> {
    state.remove_server(parse_id(&id)?).map_err(CmdError::from)
}

#[tauri::command]
pub async fn select_server(state: State<'_, App>, id: String) -> Result<SessionView, CmdError> {
    state
        .select_server(parse_id(&id)?)
        .await
        .map_err(CmdError::from)
}

#[tauri::command]
pub fn runtime_config(state: State<'_, App>) -> RuntimeConfig {
    state.runtime_config()
}

#[tauri::command]
pub fn set_allow_http_localhost(
    state: State<'_, App>,
    enabled: bool,
) -> Result<RuntimeConfig, CmdError> {
    state
        .set_allow_http_localhost(enabled)
        .map_err(CmdError::from)
}

#[tauri::command]
pub async fn session(state: State<'_, App>) -> Result<SessionView, CmdError> {
    state.session().await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn sign_in(state: State<'_, App>) -> Result<SessionView, CmdError> {
    state
        .sign_in(|url| {
            open::that(url.as_str())
                .map_err(|_| CoreError::msg("could not open the system browser for sign-in"))
        })
        .await
        .map_err(CmdError::from)
}

#[tauri::command]
pub async fn sign_out(state: State<'_, App>) -> Result<SessionView, CmdError> {
    state.sign_out().await.map_err(CmdError::from)
}

#[tauri::command]
pub async fn launcher(state: State<'_, App>) -> Result<Vec<LauncherLinkView>, CmdError> {
    state.launcher().await.map_err(CmdError::from)
}

#[tauri::command]
pub fn open_link(state: State<'_, App>, id: String) -> Result<(), CmdError> {
    let url = state.link_target(&id)?;
    open::that(url.as_str()).map_err(|_| CoreError::msg("could not open the system browser"))?;
    Ok(())
}

#[tauri::command]
pub fn diagnostics(state: State<'_, App>) -> String {
    state.diagnostics()
}
