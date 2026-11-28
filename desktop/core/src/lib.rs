//! AA Desktop core.
//!
//! The Tauri shell is a thin window over this crate. Tokens, network calls,
//! and URL checks live here so they can be tested without a webview.
//!
//! Signed `.aamod` packages, tier-1 manifests, and tier-2 adapters are not
//! implemented. [`crate::packages`] is the seam they will plug into.

#![forbid(unsafe_code)]

mod app;
mod http;
mod keychain;
mod links;
mod loopback;
mod modules;
mod oidc;
mod packages;
mod pkce;
mod profiles;
mod redact;
mod url_policy;

pub use app::{App, LauncherLinkView, RuntimeConfig, ServerPreview, ServerView, SessionView};
pub use keychain::{KeychainError, OsKeychain, RefreshTokenStore};
pub use modules::{
    ModuleBody, ModuleError, ModuleMethod, ModuleResponse, ModuleScopeView, ModuleView,
};
pub use packages::PackageInstall;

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
