//! AA Desktop core.
//!
//! The Tauri shell is a thin window over this crate. Tokens, network calls,
//! and URL checks live here so they can be tested without a webview.
//!
//! Signed `.aamod` packages, tier-1 manifests, and tier-2 adapters are not
//! implemented. [`crate::packages`] is the seam they will plug into.

#![forbid(unsafe_code)]

mod activity;
mod alerts;
mod app;
mod eve_text;
mod gamelog;
mod http;
mod intel_hub;
mod intel_parse;
mod keychain;
mod links;
mod local_chat;
mod local_intel;
mod loopback;
mod modules;
mod new_eden;
mod oidc;
mod packages;
mod pilotstats;
mod pkce;
mod portraits;
mod profiles;
mod range;
mod redact;
mod route;
mod scan;
mod schematic;
mod sounds;
mod url_policy;
mod watcher;
mod wormhole;

pub use activity::{
    dotlan_system_url, fetch_sovereignty, fetch_system_jumps, fetch_system_kills, interpret_jumps,
    interpret_kills, interpret_sovereignty, zkill_system_url, ActivityCache, ActivityView,
    JumpCache, JumpCount, KillCount, SovCache, SovSystem,
};
pub use alerts::{Alert, AlertRules};
pub use app::{
    App, LauncherLinkView, LinkedCharacter, RuntimeConfig, ServerPreview, ServerView, SessionView,
};
pub use gamelog::RecentResult;
pub use intel_hub::{default_log_root, AltView, IntelHealth, IntelHub, TickerRow, WatchReport};
pub use keychain::{probe_os_keychain, KeychainError, OsKeychain, RefreshTokenStore};
pub use local_intel::{
    assemble_pilots, interpret_affiliation, interpret_ids, interpret_names, limited_message,
    post_public, zkill_entity_url, PilotAffiliation, AFFILIATION_URL, IDS_URL, LOCAL_USER_AGENT,
    NAMES_URL,
};
pub use modules::{
    ModuleBody, ModuleError, ModuleMethod, ModuleResponse, ModuleScopeView, ModuleView,
};
pub use new_eden::{Map, MapChart};
pub use packages::PackageInstall;
pub use pilotstats::{
    call as pilotstats_call, site_page, PilotstatsCall, PilotstatsReply, READ_SCOPE,
};
pub use portraits::{cached_portrait, portrait_url, portraits_data_url, store_portrait};
pub use range::systems_in_range;
pub use redact::redact;
pub use route::{
    merge_bridges, parse_bridges, parse_esi_bridge_report, plan_avoiding, plan_route,
    remove_bridge, replace_esi_bridges, AnsiblexBridge, EsiBridgeReport, RouteHop, RouteMode,
    RoutePlan,
};
pub use scan::{classify, parse_dscan, parse_local, ship_class, DscanReport, ScanKind};
pub use schematic::{layout_region, Schematic, SchematicCard, SchematicLink};
pub use sounds::{
    acceptable_audio, audio_data_url, bundled_wav, clamp_volume, mute_deadline, silenced, tone_id,
    SoundPrefs, CUSTOM, DEEP, PING, SOFT,
};
pub use url_policy::ADMIN_PATH;
pub use watcher::{GamelogWatcher, WatchState, WatchStatus, WatchView, SCAN_INTERVAL};
pub use wormhole::{
    chain_endpoint, chain_token, clear_chain_token, fetch_chains, parse_chains, set_chain_token,
    WormholeConfig, WormholeJump, WORMHOLE_ACCOUNT,
};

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
