//! AA Desktop core.
//!
//! The Tauri shell is a thin window over this crate. Tokens, network calls,
//! and URL checks live here so they can be tested without a webview.
//!
//! Signed `.aamod` packages, tier-1 manifests, and tier-2 adapters are not
//! implemented. [`crate::packages`] is the seam they will plug into.

#![forbid(unsafe_code)]

mod app;
mod gamelog;
mod http;
mod keychain;
mod links;
mod loopback;
mod modules;
mod oidc;
mod packages;
mod pilotstats;
mod pkce;
mod profiles;
mod redact;
mod url_policy;
mod watcher;

pub use app::{
    App, LauncherLinkView, LinkedCharacter, RuntimeConfig, ServerPreview, ServerView, SessionView,
};
pub use gamelog::RecentResult;
pub use keychain::{KeychainError, OsKeychain, RefreshTokenStore};
pub use modules::{
    ModuleBody, ModuleError, ModuleMethod, ModuleResponse, ModuleScopeView, ModuleView,
};
pub use packages::PackageInstall;
pub use pilotstats::{
    call as pilotstats_call, site_page, PilotstatsCall, PilotstatsReply, READ_SCOPE,
};
pub use url_policy::ADMIN_PATH;
pub use watcher::{GamelogWatcher, WatchState, WatchStatus, WatchView, SCAN_INTERVAL};

#[cfg(test)]
mod flow;
#[cfg(test)]
mod shell_config;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("{0}")]
    Message(String),
}

impl CoreError {
    pub fn msg(text: impl Into<String>) -> Self {
        Self::Message(text.into())
    }
}
