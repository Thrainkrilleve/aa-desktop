//! The core the shell calls: profiles, sign-in, the launcher, and module calls.

use crate::http::{self, API_LIMIT};
use crate::keychain::{KeychainError, OsKeychain, RefreshTokenStore};
use crate::links;
pub use crate::links::LauncherLinkView;
use crate::loopback::{Loopback, LoopbackError};
use crate::modules::{self, ModuleBody, ModuleError, ModuleMethod, ModuleResponse, ModuleView};
use crate::oidc::{self, Discovered, TokenError};
use crate::profiles::{ProfileStore, ServerProfile};
use crate::redact::redact;
use crate::url_policy::{self, ServerOrigin};
use crate::CoreError;
use chrono::{DateTime, Duration, Utc};
use reqwest::Client;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration as StdDuration;
use url::Url;
use uuid::Uuid;
use zeroize::Zeroize;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerView {
    pub id: Uuid,
    pub display_name: String,
    pub base_url: String,
    pub host_unicode: String,
    pub host_ascii: String,
    pub mixed_script: bool,
    pub development: bool,
    pub created_at: DateTime<Utc>,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ServerPreview {
    pub base_url: String,
    pub host_unicode: String,
    pub host_ascii: String,
    pub mixed_script: bool,
    pub development: bool,
    pub tls: String,
    pub client_id: String,
    pub warnings: Vec<String>,
    /// From discovery `site_name`, when the server sends one.
    pub site_name: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LinkedCharacter {
    pub character_id: i64,
    pub character_name: String,
    pub corporation_id: Option<i64>,
    pub corporation_name: Option<String>,
    pub corporation_ticker: Option<String>,
    pub alliance_id: Option<i64>,
    pub alliance_name: Option<String>,
    pub alliance_ticker: Option<String>,
    pub is_main: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NamedGroup {
    pub id: Option<i64>,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub signed_in: bool,
    pub persistence: String,
    pub username: Option<String>,
    pub main_character: Option<String>,
    pub state_name: Option<String>,
    pub warning: Option<String>,
    /// Scopes the current token holds, as the bridge reports them.
    pub scopes: Vec<String>,
    /// Linked characters from `GET /me`. Empty when the server omits them.
    pub characters: Vec<LinkedCharacter>,
    pub is_staff: bool,
    pub is_superuser: bool,
    pub groups: Vec<String>,
    pub auth_groups: Vec<NamedGroup>,
    pub smart_groups: Vec<NamedGroup>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfig {
    pub allow_http_localhost: bool,
    pub can_enable_http_localhost: bool,
}

struct Secret(String);

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Clone for Secret {
    fn clone(&self) -> Self {
        Secret(self.0.clone())
    }
}

struct Session {
    access_token: Secret,
    access_expires_at: DateTime<Utc>,
    refresh_token: Option<Secret>,
    persistence: Persistence,
    username: String,
    main_character: Option<String>,
    state_name: Option<String>,
    warning: Option<String>,
    scopes: Vec<String>,
    characters: Vec<LinkedCharacter>,
    is_staff: bool,
    is_superuser: bool,
    groups: Vec<String>,
    auth_groups: Vec<NamedGroup>,
    smart_groups: Vec<NamedGroup>,
}

#[derive(Clone, Copy)]
enum Persistence {
    Keychain,
    SessionOnly,
}

impl Persistence {
    fn label(self) -> &'static str {
        match self {
            Self::Keychain => "keychain",
            Self::SessionOnly => "session-only",
        }
    }
}

pub struct App {
    http: Client,
    directory: std::path::PathBuf,
    profiles: Mutex<ProfileStore>,
    sessions: Mutex<HashMap<Uuid, Session>>,
    links: Mutex<HashMap<Uuid, Vec<LauncherLinkView>>>,
    modules: Mutex<HashMap<Uuid, Vec<ModuleView>>>,
    discovered: Mutex<HashMap<Uuid, Discovered>>,
    keychain: Arc<dyn RefreshTokenStore>,
    gates: Mutex<HashMap<Uuid, Arc<tokio::sync::Mutex<()>>>>,
    allow_http: Mutex<bool>,
    permit_dev_switch: bool,
    resumed: Mutex<HashSet<Uuid>>,
}

enum RestoreError {
    /// The refresh token was rejected. It has been deleted.
    Revoked,
    /// The token is still saved. Another attempt can use it.
    Transient(CoreError),
}

impl App {
    pub fn load(directory: &Path) -> Result<Self, CoreError> {
        Self::with_store(directory, Arc::new(OsKeychain), cfg!(debug_assertions))
    }

    pub fn with_store(
        directory: &Path,
        keychain: Arc<dyn RefreshTokenStore>,
        permit_dev_switch: bool,
    ) -> Result<Self, CoreError> {
        let profiles = ProfileStore::load(directory)?;
        let allow_http = read_dev_flag(directory);
        Ok(Self {
            http: http::client()?,
            directory: directory.to_path_buf(),
            profiles: Mutex::new(profiles),
            sessions: Mutex::new(HashMap::new()),
            links: Mutex::new(HashMap::new()),
            modules: Mutex::new(HashMap::new()),
            discovered: Mutex::new(HashMap::new()),
            keychain,
            gates: Mutex::new(HashMap::new()),
            allow_http: Mutex::new(allow_http),
            permit_dev_switch,
            resumed: Mutex::new(HashSet::new()),
        })
    }

    pub fn runtime_config(&self) -> RuntimeConfig {
        let allow = *self.allow_http.lock().expect("config");
        RuntimeConfig {
            allow_http_localhost: allow,
            can_enable_http_localhost: self.permit_dev_switch || allow,
        }
    }

    pub fn set_allow_http_localhost(&self, enabled: bool) -> Result<RuntimeConfig, CoreError> {
        let mut allow = self.allow_http.lock().expect("config");
        if enabled && !*allow && !self.permit_dev_switch {
            return Err(CoreError::msg(
                "development servers stay off unless you set allowHttpLocalhost to true in config.json and restart",
            ));
        }
        *allow = enabled;
        write_dev_flag(&self.directory, enabled)?;
        Ok(RuntimeConfig {
            allow_http_localhost: enabled,
            can_enable_http_localhost: self.permit_dev_switch || enabled,
        })
    }

    pub fn list_servers(&self) -> Vec<ServerView> {
        let profiles = self.profiles.lock().expect("profiles");
        let active = profiles.active_id();
        profiles
            .servers()
            .iter()
            .map(|server| view_server(server, active == Some(server.id)))
            .collect()
    }

    pub async fn preview_server(&self, url: &str) -> Result<ServerPreview, CoreError> {
        let origin = self.parse_origin(url)?;
        let discovered = self.probe(&origin).await?;
        Ok(preview(&origin, &discovered))
    }

    pub async fn add_server(&self, name: &str, url: &str) -> Result<ServerView, CoreError> {
        let origin = self.parse_origin(url)?;
        let _ = self.probe(&origin).await?;
        let mut profiles = self.profiles.lock().expect("profiles");
        let profile = profiles.insert(name, origin)?;
        Ok(view_server(&profile, true))
    }

    pub fn rename_server(&self, id: Uuid, name: &str) -> Result<ServerView, CoreError> {
        let mut profiles = self.profiles.lock().expect("profiles");
        let profile = profiles.rename(id, name)?;
        let active = profiles.active_id() == Some(id);
        Ok(view_server(&profile, active))
    }

    pub fn remove_server(&self, id: Uuid) -> Result<(), CoreError> {
        let mut profiles = self.profiles.lock().expect("profiles");
        profiles.remove(id)?;
        drop(profiles);
        self.sessions.lock().expect("sessions").remove(&id);
        self.links.lock().expect("links").remove(&id);
        self.modules.lock().expect("modules").remove(&id);
        self.discovered.lock().expect("discovered").remove(&id);
        self.resumed.lock().expect("resumed").remove(&id);
        match self.keychain.delete(&id.to_string()) {
            Ok(()) | Err(KeychainError::Unavailable) => Ok(()),
            Err(KeychainError::Failed(message)) => Err(CoreError::msg(format!(
                "the server was removed, but the keychain item could not be deleted: {message}"
            ))),
        }
    }

    pub async fn select_server(&self, id: Uuid) -> Result<SessionView, CoreError> {
        {
            let mut profiles = self.profiles.lock().expect("profiles");
            profiles.select(id)?;
        }
        self.resume_active().await
    }

    pub async fn session(&self) -> Result<SessionView, CoreError> {
        self.resume_active().await
    }

    /// Restore every saved server from the keychain. Startup calls this so a
    /// server the user is not looking at is already signed in when they switch
    /// to it. A network failure leaves the saved token in place.
    pub async fn resume_saved(&self) {
        let servers = {
            let profiles = self.profiles.lock().expect("profiles");
            profiles.servers().to_vec()
        };
        for server in servers {
            let _ = self.resume(&server).await;
        }
    }

    pub async fn sign_in<F>(&self, open_browser: F) -> Result<SessionView, CoreError>
    where
        F: FnOnce(&Url) -> Result<(), CoreError>,
    {
        let profile = self.active_profile()?;
        self.sign_in_profile(&profile, open_browser).await
    }

    async fn sign_in_profile<F>(
        &self,
        profile: &ServerProfile,
        open_browser: F,
    ) -> Result<SessionView, CoreError>
    where
        F: FnOnce(&Url) -> Result<(), CoreError>,
    {
        let profile = profile.clone();
        let base = self.allowed_base(&profile)?;
        let discovered = oidc::discover(&self.http, &base).await?;
        let loopback = Loopback::bind().map_err(|_| {
            CoreError::msg("could not listen on 127.0.0.1 for the sign-in redirect")
        })?;
        let scope = oidc::login_scope(&discovered, &profile.module_scopes);
        let pending = oidc::start_login(&discovered, &loopback.redirect_uri(), &scope);
        let expected_state = pending.state.clone();
        let wait = tokio::task::spawn_blocking(move || {
            loopback.wait(&expected_state, StdDuration::from_secs(120))
        });
        open_browser(&pending.authorize_url)?;
        let callback = wait
            .await
            .map_err(|_| CoreError::msg("sign-in was interrupted"))?
            .map_err(loopback_message)?;
        let tokens =
            match oidc::exchange_code(&self.http, &discovered, &pending, &callback.code).await {
                Ok(tokens) => tokens,
                Err(TokenError::InvalidGrant) => {
                    return Err(CoreError::msg("the authorization code was rejected"));
                }
                Err(TokenError::Other(error)) => return Err(error),
            };
        let id_token = tokens
            .id_token
            .as_deref()
            .ok_or_else(|| CoreError::msg("the server did not return an ID token"))?;
        let jwks = http::get_bytes(&self.http, &discovered.jwks, http::DISCOVERY_LIMIT).await?;
        oidc::validate_id_token(
            id_token,
            &jwks,
            &discovered.issuer,
            &discovered.client_id,
            Some(&pending.nonce),
        )?;
        self.finish_login(profile.id, &base, discovered, tokens)
            .await
    }

    pub async fn sign_out(&self) -> Result<SessionView, CoreError> {
        let Some(profile) = self.active_profile().ok() else {
            return Ok(signed_out(None));
        };
        let session = self.sessions.lock().expect("sessions").remove(&profile.id);
        if let Some(session) = session {
            if let Some(refresh) = session.refresh_token.as_ref() {
                if let Ok(discovered) = self.discovery_for(&profile).await {
                    let _ = oidc::revoke(&self.http, &discovered, &refresh.0).await;
                }
            }
        }
        let _ = self.keychain.delete(&profile.id.to_string());
        self.links.lock().expect("links").remove(&profile.id);
        self.modules.lock().expect("modules").remove(&profile.id);
        Ok(signed_out(None))
    }

    pub async fn launcher(&self) -> Result<Vec<LauncherLinkView>, CoreError> {
        let profile = self.active_profile()?;
        let _ = self.resume_active().await?;
        let (links, _) = self.fetch_modules(&profile).await?;
        Ok(links)
    }

    /// Modules the active server lists for this user, with whether each is
    /// turned on here and whether the token already holds its scopes.
    pub async fn modules(&self) -> Result<Vec<ModuleView>, CoreError> {
        let profile = self.active_profile()?;
        let _ = self.resume_active().await?;
        let (_, modules) = self.fetch_modules(&profile).await?;
        Ok(modules)
    }

    /// Turn a module on for the active server. If the token does not hold
    /// the module's scopes yet, this runs the browser sign-in again asking
    /// for them (consent). If that fails, or the server does not grant them,
    /// the module stays off.
    pub async fn enable_module<F>(
        &self,
        id: &str,
        open_browser: F,
    ) -> Result<Vec<ModuleView>, CoreError>
    where
        F: FnOnce(&Url) -> Result<(), CoreError>,
    {
        let profile = self.active_profile()?;
        let _ = self.resume_active().await?;
        let (_, listed) = self.fetch_modules(&profile).await?;
        let module = listed
            .iter()
            .find(|module| module.id == id)
            .cloned()
            .ok_or_else(|| CoreError::msg("this server does not offer that module to you"))?;
        let previous = profile.module_scopes.clone();
        let mut wanted = previous.clone();
        wanted.extend(module.scope_names());
        self.set_module_scopes(profile.id, wanted)?;
        if module.fully_granted() {
            let (_, modules) = self.fetch_modules(&self.profile(profile.id)?).await?;
            return Ok(modules);
        }
        let updated = self.profile(profile.id)?;
        if let Err(error) = self.sign_in_profile(&updated, open_browser).await {
            let _ = self.set_module_scopes(profile.id, previous);
            return Err(error);
        }
        let (_, modules) = self.fetch_modules(&updated).await?;
        let granted = modules
            .iter()
            .find(|module| module.id == id)
            .is_some_and(ModuleView::fully_granted);
        if !granted {
            let _ = self.set_module_scopes(profile.id, previous);
            let (_, modules) = self.fetch_modules(&self.profile(profile.id)?).await?;
            let _ = modules;
            return Err(CoreError::msg(
                "the server did not grant this module's access. Ask an admin to register its scope",
            ));
        }
        Ok(modules)
    }

    /// Turn a module off for the active server. The core stops calling it at
    /// once; the token drops its scope at the next sign-in.
    pub async fn disable_module(&self, id: &str) -> Result<Vec<ModuleView>, CoreError> {
        let profile = self.active_profile()?;
        let remaining: Vec<String> = profile
            .module_scopes
            .iter()
            .filter(|scope| modules::module_of_scope(scope) != Some(id))
            .cloned()
            .collect();
        self.set_module_scopes(profile.id, remaining)?;
        let updated = self.profile(profile.id)?;
        let mut cache = self.modules.lock().expect("modules");
        let list = cache.entry(profile.id).or_default();
        for module in list.iter_mut() {
            module.enabled = module
                .scopes
                .iter()
                .all(|scope| updated.module_scopes.contains(&scope.name));
        }
        Ok(list.clone())
    }

    /// Call `path` inside module `module_id`'s namespace on server
    /// `profile_id`. The module must be listed by the server for this user and
    /// turned on here. The token is attached here and never leaves the core.
    /// A 401 refreshes the token once and retries once.
    pub async fn module_request(
        &self,
        profile_id: Uuid,
        module_id: &str,
        method: ModuleMethod,
        path: &str,
        query: &[(&str, &str)],
        body: &ModuleBody,
    ) -> Result<ModuleResponse, ModuleError> {
        let profile = self.profile(profile_id)?;
        if !profile
            .module_scopes
            .iter()
            .any(|scope| modules::module_of_scope(scope) == Some(module_id))
        {
            return Err(ModuleError::NotEnabled);
        }
        let base = self.allowed_base(&profile)?;
        let url = modules::module_url_query(&base, module_id, path, query)?;
        if !self.resume(&profile).await.signed_in {
            return Err(ModuleError::SignedOut);
        }
        let listed = {
            let cached = self
                .modules
                .lock()
                .expect("modules")
                .get(&profile_id)
                .cloned();
            match cached {
                Some(list) => list,
                None => self.fetch_modules(&profile).await?.1,
            }
        };
        if !listed
            .iter()
            .any(|module| module.id == module_id && module.enabled)
        {
            return Err(ModuleError::NotEnabled);
        }

        let token = self
            .access_token(profile_id)
            .await
            .map_err(|_| ModuleError::SignedOut)?;
        let mut reply =
            http::send_module(&self.http, method, &url, &token, body, API_LIMIT).await?;
        if reply.status == reqwest::StatusCode::UNAUTHORIZED {
            let fresh = self
                .refresh_after_unauthorized(profile_id, &token)
                .await
                .map_err(|_| ModuleError::SignedOut)?;
            reply = http::send_module(&self.http, method, &url, &fresh, body, API_LIMIT).await?;
            if reply.status == reqwest::StatusCode::UNAUTHORIZED {
                return Err(ModuleError::SignedOut);
            }
        }
        let value: serde_json::Value = if reply.body.is_empty() {
            serde_json::Value::Null
        } else if reply.json {
            serde_json::from_slice(&reply.body)
                .map_err(|_| CoreError::msg("the module response was not valid JSON"))?
        } else {
            return Err(ModuleError::Other(CoreError::msg(format!(
                "the module answered HTTP {} without JSON",
                reply.status.as_u16()
            ))));
        };
        match reply.status.as_u16() {
            403 => match value.get("detail").and_then(serde_json::Value::as_str) {
                Some("insufficient_scope") => Err(ModuleError::NeedsConsent),
                _ => Err(ModuleError::Forbidden),
            },
            429 => Err(ModuleError::Throttled {
                retry_after: modules::retry_after_seconds(reply.retry_after.as_deref()),
            }),
            status => Ok(ModuleResponse {
                status,
                body: value,
            }),
        }
    }

    pub fn link_target(&self, id: &str) -> Result<Url, CoreError> {
        let profile = self.active_profile()?;
        let base = self.allowed_base(&profile)?;
        let links = self.links.lock().expect("links");
        let list = links
            .get(&profile.id)
            .ok_or_else(|| CoreError::msg("the app list has not been loaded"))?;
        links::open_target(&base, list, id)
    }

    /// The active server's id, if one is selected.
    pub fn active_server(&self) -> Option<Uuid> {
        self.profiles.lock().expect("profiles").active_id()
    }

    /// A page on the active server, for a site path the core itself got from
    /// the server (a Pilot Stats session page). Same rules as launcher links:
    /// one-slash path on the server's own origin.
    pub fn site_url(&self, path: &str) -> Result<Url, CoreError> {
        let profile = self.active_profile()?;
        let base = self.allowed_base(&profile)?;
        url_policy::resolve_app_path(&base, path)
    }

    pub fn diagnostics(&self) -> String {
        let profiles = self.profiles.lock().expect("profiles");
        let sessions = self.sessions.lock().expect("sessions");
        let mut lines = vec![
            "aa-desktop 0.1.0".to_string(),
            format!(
                "development-http: {}",
                *self.allow_http.lock().expect("config")
            ),
        ];
        for server in profiles.servers() {
            let persistence = sessions
                .get(&server.id)
                .map(|session| session.persistence.label())
                .unwrap_or("signed-out");
            lines.push(format!(
                "{} {} {persistence}",
                server.display_name, server.base_url
            ));
        }
        redact(&lines.join("\n"))
    }

    /// Public ESI ping. The status is the result; the body is dropped.
    pub async fn probe_esi(&self) -> Result<String, CoreError> {
        let url = Url::parse("https://esi.evetech.net/ping")
            .map_err(|_| CoreError::msg("the ESI probe URL is not valid"))?;
        let status = http::probe_status(&self.http, &url).await?;
        Ok(format!("HTTP {status}"))
    }

    /// Reachability of the selected auth server, without a token.
    pub async fn probe_active_origin(&self) -> Result<String, CoreError> {
        let profile = self.active_profile()?;
        let base = self.allowed_base(&profile)?;
        let host = base.host_str().unwrap_or("the server");
        let status = http::probe_status(&self.http, &base).await?;
        Ok(format!("{host} HTTP {status}"))
    }

    async fn finish_login(
        &self,
        id: Uuid,
        base: &Url,
        discovered: Discovered,
        tokens: oidc::TokenSet,
    ) -> Result<SessionView, CoreError> {
        let (persistence, warning) = self.persist_refresh(id, tokens.refresh_token.as_deref());
        let me = fetch_me(&self.http, &discovered.me, &tokens.access_token).await?;
        // A new grant may hold different scopes; the module list is stale.
        self.modules.lock().expect("modules").remove(&id);
        let mut warning = warning;
        if tokens.refresh_token.is_none() {
            warning = Some(
                "the server did not issue a refresh token, so this sign-in lasts until you quit"
                    .to_string(),
            );
        }
        let session = Session {
            access_token: Secret(tokens.access_token),
            access_expires_at: Utc::now() + Duration::seconds(tokens.expires_in as i64),
            refresh_token: tokens.refresh_token.map(Secret),
            persistence,
            username: me.username,
            main_character: me.main_character,
            state_name: me.state_name,
            warning: warning.clone(),
            scopes: me.scopes,
            characters: me.characters,
            is_staff: me.is_staff,
            is_superuser: me.is_superuser,
            groups: me.groups,
            auth_groups: me.auth_groups,
            smart_groups: me.smart_groups,
        };
        let view = session_view(&session);
        self.sessions.lock().expect("sessions").insert(id, session);
        self.discovered
            .lock()
            .expect("discovered")
            .insert(id, discovered);
        self.resumed.lock().expect("resumed").insert(id);
        let _ = base;
        Ok(view)
    }

    fn persist_refresh(&self, id: Uuid, refresh: Option<&str>) -> (Persistence, Option<String>) {
        let Some(refresh) = refresh else {
            return (Persistence::SessionOnly, None);
        };
        match self.keychain.set(&id.to_string(), refresh) {
            Ok(()) => (Persistence::Keychain, None),
            Err(_) => (
                Persistence::SessionOnly,
                Some(
                    "the OS keychain is not available, so this sign-in stays in memory until you quit"
                        .to_string(),
                ),
            ),
        }
    }

    async fn resume_active(&self) -> Result<SessionView, CoreError> {
        let profile = match self.active_profile() {
            Ok(profile) => profile,
            Err(_) => return Ok(signed_out(None)),
        };
        Ok(self.resume(&profile).await)
    }

    /// The session for `profile`, restoring it from the keychain if there is
    /// none in memory.
    ///
    /// A revoked refresh token is remembered for this process. A missing
    /// token is not: the next call reads the keychain again, so a token that
    /// shows up after the first look still restores the session. A network
    /// failure is not remembered either. One call also retries a few times,
    /// so a blip at startup does not look like a signed-out server.
    async fn resume(&self, profile: &ServerProfile) -> SessionView {
        if let Some(view) = self.cached_session(profile.id) {
            return view;
        }
        let gate = self.gate(profile.id);
        let _guard = gate.lock().await;
        if let Some(view) = self.cached_session(profile.id) {
            return view;
        }
        if self.resumed.lock().expect("resumed").contains(&profile.id) {
            return signed_out(None);
        }
        let refresh = match self.keychain.get(&profile.id.to_string()) {
            Ok(value) => value,
            Err(KeychainError::Unavailable) => {
                return signed_out(Some(
                    "no OS keychain is available. Sign-in lasts until you quit the app".to_string(),
                ));
            }
            Err(KeychainError::Failed(_)) => {
                return signed_out(Some(
                    "the OS keychain could not be read. Sign in again".to_string(),
                ));
            }
        };
        let Some(refresh) = refresh else {
            // A miss is not remembered. A token that is readable a moment
            // later (keychain not ready, or the first read raced the write)
            // must still restore. Revoked tokens are the ones that stick.
            return signed_out(None);
        };
        let mut last = String::new();
        for attempt in 0..3 {
            if attempt > 0 {
                tokio::time::sleep(StdDuration::from_millis(200)).await;
            }
            match self.restore_with(profile, &refresh).await {
                Ok(view) => {
                    self.resumed.lock().expect("resumed").insert(profile.id);
                    return view;
                }
                Err(RestoreError::Revoked) => {
                    self.resumed.lock().expect("resumed").insert(profile.id);
                    return signed_out(Some(
                        "the saved sign-in expired. Sign in again".to_string(),
                    ));
                }
                Err(RestoreError::Transient(error)) => last = error.to_string(),
            }
        }
        signed_out(Some(last))
    }

    fn cached_session(&self, id: Uuid) -> Option<SessionView> {
        self.sessions
            .lock()
            .expect("sessions")
            .get(&id)
            .map(session_view)
    }

    async fn restore_with(
        &self,
        profile: &ServerProfile,
        refresh: &str,
    ) -> Result<SessionView, RestoreError> {
        let base = self
            .allowed_base(profile)
            .map_err(RestoreError::Transient)?;
        let discovered = oidc::discover(&self.http, &base)
            .await
            .map_err(RestoreError::Transient)?;
        self.apply_refresh(profile.id, &discovered, refresh).await
    }

    async fn access_token(&self, id: Uuid) -> Result<String, CoreError> {
        self.token_with_refresh(id, None).await
    }

    /// After a 401 with `used`: refresh unless another call already replaced
    /// that token (single flight per server).
    async fn refresh_after_unauthorized(&self, id: Uuid, used: &str) -> Result<String, CoreError> {
        self.token_with_refresh(id, Some(used)).await
    }

    async fn token_with_refresh(
        &self,
        id: Uuid,
        rejected: Option<&str>,
    ) -> Result<String, CoreError> {
        let gate = self.gate(id);
        let _guard = gate.lock().await;
        if let Some(session) = self.sessions.lock().expect("sessions").get(&id) {
            let current = session.access_token.0.as_str();
            let usable = match rejected {
                Some(used) => current != used,
                None => session.access_expires_at > Utc::now() + Duration::seconds(15),
            };
            if usable {
                return Ok(current.to_string());
            }
        }
        let refresh = self
            .sessions
            .lock()
            .expect("sessions")
            .get(&id)
            .and_then(|session| session.refresh_token.as_ref().map(|token| token.0.clone()));
        let Some(refresh) = refresh else {
            return Err(CoreError::msg("sign in to this server"));
        };
        let profile = self.profile(id)?;
        let discovered = self.discovery_for(&profile).await?;
        let view = self
            .apply_refresh(id, &discovered, &refresh)
            .await
            .map_err(|error| match error {
                RestoreError::Revoked => CoreError::msg("the saved sign-in expired. Sign in again"),
                RestoreError::Transient(error) => error,
            })?;
        if !view.signed_in {
            return Err(CoreError::msg("sign in to this server"));
        }
        self.sessions
            .lock()
            .expect("sessions")
            .get(&id)
            .map(|session| session.access_token.0.clone())
            .ok_or_else(|| CoreError::msg("sign in to this server"))
    }

    async fn apply_refresh(
        &self,
        id: Uuid,
        discovered: &Discovered,
        refresh: &str,
    ) -> Result<SessionView, RestoreError> {
        let tokens = match oidc::refresh_tokens(&self.http, discovered, refresh).await {
            Ok(tokens) => tokens,
            Err(TokenError::InvalidGrant) => {
                let _ = self.keychain.delete(&id.to_string());
                self.sessions.lock().expect("sessions").remove(&id);
                return Err(RestoreError::Revoked);
            }
            Err(TokenError::Other(error)) => return Err(RestoreError::Transient(error)),
        };
        let new_refresh = tokens.refresh_token.as_deref().unwrap_or(refresh);
        // The server may already have revoked `refresh`. Store its replacement
        // before anything else can fail, or the next launch has no usable token.
        let (persistence, mut warning) = match self.keychain.set(&id.to_string(), new_refresh) {
            Ok(()) => (Persistence::Keychain, None),
            Err(_) => (
                Persistence::SessionOnly,
                Some(
                    "the OS keychain is not available, so this sign-in stays in memory until you quit"
                        .to_string(),
                ),
            ),
        };
        if let Some(id_token) = tokens.id_token.as_deref() {
            let jwks = http::get_bytes(&self.http, &discovered.jwks, http::DISCOVERY_LIMIT)
                .await
                .map_err(RestoreError::Transient)?;
            if let Err(error) = oidc::validate_id_token(
                id_token,
                &jwks,
                &discovered.issuer,
                &discovered.client_id,
                None,
            ) {
                // /me is what proves the access token. A bad optional ID token
                // must not discard the refresh token we just stored.
                warning.get_or_insert_with(|| error.to_string());
            }
        }
        let me = fetch_me(&self.http, &discovered.me, &tokens.access_token)
            .await
            .map_err(RestoreError::Transient)?;
        let session = Session {
            access_token: Secret(tokens.access_token),
            access_expires_at: Utc::now() + Duration::seconds(tokens.expires_in as i64),
            refresh_token: Some(Secret(new_refresh.to_string())),
            persistence,
            username: me.username,
            main_character: me.main_character,
            state_name: me.state_name,
            warning: warning.clone(),
            scopes: me.scopes,
            characters: me.characters,
            is_staff: me.is_staff,
            is_superuser: me.is_superuser,
            groups: me.groups,
            auth_groups: me.auth_groups,
            smart_groups: me.smart_groups,
        };
        let view = session_view(&session);
        self.sessions.lock().expect("sessions").insert(id, session);
        self.discovered
            .lock()
            .expect("discovered")
            .insert(id, discovered.clone());
        Ok(view)
    }

    /// `GET /modules` for `profile`: launcher links and modules, both cached.
    async fn fetch_modules(
        &self,
        profile: &ServerProfile,
    ) -> Result<(Vec<LauncherLinkView>, Vec<ModuleView>), CoreError> {
        let base = self.allowed_base(profile)?;
        let access = self.access_token(profile.id).await?;
        let discovered = self.discovery_for(profile).await?;
        let bytes = http::get_authed(&self.http, &discovered.modules, &access, API_LIMIT).await?;
        // Advertised packages are not installed. The links still work.
        let (links, _packages) = links::parse_modules(&base, &bytes)?;
        let modules = modules::parse_modules(&bytes, &profile.module_scopes)?;
        self.links
            .lock()
            .expect("links")
            .insert(profile.id, links.clone());
        self.modules
            .lock()
            .expect("modules")
            .insert(profile.id, modules.clone());
        Ok((links, modules))
    }

    /// `GET /api/desktop/v1/intel/bridges/` on the active server.
    pub async fn esi_jump_bridges(&self) -> Result<crate::route::EsiBridgeReport, CoreError> {
        let profile = self.active_profile()?;
        let access = self.access_token(profile.id).await?;
        let discovered = self.discovery_for(&profile).await?;
        let url = crate::oidc::intel_bridges_url(&discovered.me);
        let bytes = match http::get_authed(&self.http, &url, &access, API_LIMIT).await {
            Ok(bytes) => bytes,
            Err(error) if error.to_string().contains("404") => {
                return Err(CoreError::msg(
                    "this Alliance Auth server does not offer jump-bridge sync yet",
                ));
            }
            Err(error) => return Err(error),
        };
        crate::route::parse_esi_bridge_report(&bytes)
    }

    pub(crate) fn profile(&self, id: Uuid) -> Result<ServerProfile, CoreError> {
        let profiles = self.profiles.lock().expect("profiles");
        profiles
            .servers()
            .iter()
            .find(|server| server.id == id)
            .cloned()
            .ok_or_else(|| CoreError::msg("that server is not in the list"))
    }

    fn set_module_scopes(&self, id: Uuid, scopes: Vec<String>) -> Result<(), CoreError> {
        self.profiles
            .lock()
            .expect("profiles")
            .set_module_scopes(id, scopes)
    }

    async fn discovery_for(&self, profile: &ServerProfile) -> Result<Discovered, CoreError> {
        if let Some(discovered) = self.discovered.lock().expect("discovered").get(&profile.id) {
            return Ok(discovered.clone());
        }
        let base = self.allowed_base(profile)?;
        let discovered = oidc::discover(&self.http, &base).await?;
        self.discovered
            .lock()
            .expect("discovered")
            .insert(profile.id, discovered.clone());
        Ok(discovered)
    }

    fn gate(&self, id: Uuid) -> Arc<tokio::sync::Mutex<()>> {
        let mut gates = self.gates.lock().expect("gates");
        gates
            .entry(id)
            .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(())))
            .clone()
    }

    fn active_profile(&self) -> Result<ServerProfile, CoreError> {
        let profiles = self.profiles.lock().expect("profiles");
        profiles
            .active()
            .cloned()
            .ok_or_else(|| CoreError::msg("add an Alliance Auth server first"))
    }

    fn parse_origin(&self, url: &str) -> Result<ServerOrigin, CoreError> {
        url_policy::parse_server_url(url, *self.allow_http.lock().expect("config"))
    }

    fn allowed_base(&self, profile: &ServerProfile) -> Result<Url, CoreError> {
        if profile.development && !*self.allow_http.lock().expect("config") {
            return Err(CoreError::msg(
                "this is a development server. Enable development servers before connecting",
            ));
        }
        let base = Url::parse(&profile.base_url)
            .map_err(|_| CoreError::msg("the saved server URL is not valid"))?;
        if profile.development {
            check_dev_loopback(&base)?;
        }
        Ok(base)
    }

    async fn probe(&self, origin: &ServerOrigin) -> Result<Discovered, CoreError> {
        let base = Url::parse(&origin.base_url)
            .map_err(|_| CoreError::msg("the server URL is not valid"))?;
        if origin.development {
            check_dev_loopback(&base)?;
        }
        oidc::discover(&self.http, &base).await.map_err(|error| {
            if origin.development {
                error
            } else {
                CoreError::msg(format!(
                    "could not verify TLS and discovery for {}: {error}",
                    origin.host_unicode
                ))
            }
        })
    }
}

/// A development (http) server must be on this machine.
fn check_dev_loopback(base: &Url) -> Result<(), CoreError> {
    let host = base.host_str().unwrap_or("");
    let port = base.port_or_known_default().unwrap_or(80);
    if url_policy::dev_host_is_loopback(host, port) {
        Ok(())
    } else {
        Err(CoreError::msg(
            "a development server must resolve to this computer (127.0.0.1 or ::1) only",
        ))
    }
}

fn view_server(server: &ServerProfile, active: bool) -> ServerView {
    ServerView {
        id: server.id,
        display_name: server.display_name.clone(),
        base_url: server.base_url.clone(),
        host_unicode: server.host_unicode.clone(),
        host_ascii: server.host_ascii.clone(),
        mixed_script: server.mixed_script,
        development: server.development,
        created_at: server.created_at,
        active,
    }
}

fn preview(origin: &ServerOrigin, discovered: &Discovered) -> ServerPreview {
    let mut warnings = Vec::new();
    if origin.mixed_script {
        warnings.push(format!(
            "this host mixes Unicode scripts. Check {} against {}",
            origin.host_unicode, origin.host_ascii
        ));
    }
    if origin.development {
        warnings.push("development server, no TLS".to_string());
    }
    ServerPreview {
        base_url: origin.base_url.clone(),
        host_unicode: origin.host_unicode.clone(),
        host_ascii: origin.host_ascii.clone(),
        mixed_script: origin.mixed_script,
        development: origin.development,
        tls: if origin.development {
            "development-no-tls".to_string()
        } else {
            "verified".to_string()
        },
        client_id: discovered.client_id.clone(),
        warnings,
        site_name: discovered.site_name.clone(),
    }
}

fn session_view(session: &Session) -> SessionView {
    SessionView {
        signed_in: true,
        persistence: session.persistence.label().to_string(),
        username: Some(session.username.clone()),
        main_character: session.main_character.clone(),
        state_name: session.state_name.clone(),
        warning: session.warning.clone(),
        scopes: session.scopes.clone(),
        characters: session.characters.clone(),
        is_staff: session.is_staff,
        is_superuser: session.is_superuser,
        groups: session.groups.clone(),
        auth_groups: session.auth_groups.clone(),
        smart_groups: session.smart_groups.clone(),
    }
}

fn signed_out(warning: Option<String>) -> SessionView {
    SessionView {
        signed_in: false,
        persistence: "signed-out".to_string(),
        username: None,
        main_character: None,
        state_name: None,
        warning,
        scopes: Vec::new(),
        characters: Vec::new(),
        is_staff: false,
        is_superuser: false,
        groups: Vec::new(),
        auth_groups: Vec::new(),
        smart_groups: Vec::new(),
    }
}

fn loopback_message(error: LoopbackError) -> CoreError {
    let text = match error {
        LoopbackError::Timeout => "sign-in timed out before the browser redirected back",
        LoopbackError::Rejected | LoopbackError::WrongHost | LoopbackError::InvalidRequest => {
            "the sign-in redirect was rejected"
        }
        LoopbackError::MissingCode => "the sign-in redirect did not include a code",
        LoopbackError::ProviderDenied => "sign-in was cancelled",
        LoopbackError::Bind | LoopbackError::Io => "the local sign-in redirect failed",
    };
    CoreError::msg(text)
}

struct Me {
    username: String,
    main_character: Option<String>,
    state_name: Option<String>,
    scopes: Vec<String>,
    characters: Vec<LinkedCharacter>,
    is_staff: bool,
    is_superuser: bool,
    groups: Vec<String>,
    auth_groups: Vec<NamedGroup>,
    smart_groups: Vec<NamedGroup>,
}

async fn fetch_me(http: &Client, url: &Url, access_token: &str) -> Result<Me, CoreError> {
    let bytes = http::get_authed(http, url, access_token, API_LIMIT).await?;
    let value: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| CoreError::msg("the account response was not valid"))?;
    let username = value
        .get("username")
        .and_then(serde_json::Value::as_str)
        .filter(|name| !name.is_empty() && name.len() <= 150)
        .ok_or_else(|| CoreError::msg("the account response had no username"))?
        .to_string();
    let main = value
        .pointer("/main_character/character_name")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let state = value
        .get("state")
        .and_then(serde_json::Value::as_str)
        .map(str::to_string);
    let scopes = value
        .get("scopes")
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter(|scope| scope.len() <= 100 && !scope.chars().any(char::is_whitespace))
                .take(100)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    Ok(Me {
        username,
        main_character: main,
        state_name: state,
        scopes,
        characters: characters_from_me(&value),
        is_staff: value.get("is_staff").and_then(serde_json::Value::as_bool) == Some(true),
        is_superuser: value
            .get("is_superuser")
            .and_then(serde_json::Value::as_bool)
            == Some(true),
        groups: name_list(value.get("groups")),
        auth_groups: group_list(value.get("auth_groups")),
        smart_groups: group_list(value.get("smart_groups")),
    })
}

fn name_list(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(serde_json::Value::as_str)
                .filter_map(|name| plain_label(name, 80))
                .take(40)
                .collect()
        })
        .unwrap_or_default()
}

fn group_list(value: Option<&serde_json::Value>) -> Vec<NamedGroup> {
    let Some(items) = value.and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let name = plain_label(item.get("name")?.as_str()?, 80)?;
            let id = item
                .get("id")
                .and_then(serde_json::Value::as_i64)
                .filter(|id| *id > 0);
            Some(NamedGroup { id, name })
        })
        .take(40)
        .collect()
}

fn characters_from_me(value: &serde_json::Value) -> Vec<LinkedCharacter> {
    let Some(items) = value
        .get("characters")
        .and_then(serde_json::Value::as_array)
    else {
        return Vec::new();
    };
    let mut characters = Vec::new();
    for item in items.iter().take(40) {
        let Some(character) = one_character(item) else {
            continue;
        };
        if characters
            .iter()
            .any(|existing: &LinkedCharacter| existing.character_id == character.character_id)
        {
            continue;
        }
        characters.push(character);
    }
    characters.sort_by(|left, right| {
        right
            .is_main
            .cmp(&left.is_main)
            .then_with(|| left.character_name.cmp(&right.character_name))
    });
    characters
}

fn one_character(item: &serde_json::Value) -> Option<LinkedCharacter> {
    let character_id = item.get("character_id")?.as_i64().filter(|id| *id > 0)?;
    let character_name = plain_label(item.get("character_name")?.as_str()?, 80)?;
    Some(LinkedCharacter {
        character_id,
        character_name,
        corporation_id: optional_id(item, "corporation_id"),
        corporation_name: optional_label(item, "corporation_name"),
        corporation_ticker: optional_label(item, "corporation_ticker"),
        alliance_id: optional_id(item, "alliance_id"),
        alliance_name: optional_label(item, "alliance_name"),
        alliance_ticker: optional_label(item, "alliance_ticker"),
        is_main: item.get("is_main").and_then(serde_json::Value::as_bool) == Some(true),
    })
}

fn optional_id(item: &serde_json::Value, name: &str) -> Option<i64> {
    item.get(name)?.as_i64().filter(|id| *id > 0)
}

fn optional_label(item: &serde_json::Value, name: &str) -> Option<String> {
    plain_label(item.get(name)?.as_str()?, 80)
}

fn plain_label(value: &str, limit: usize) -> Option<String> {
    let text = value.trim();
    if text.is_empty() || text.chars().count() > limit {
        return None;
    }
    if text.contains(['<', '>']) || text.chars().any(|ch| ch.is_control()) {
        return None;
    }
    Some(text.to_string())
}

#[cfg(test)]
mod me_characters {
    use super::characters_from_me;

    #[test]
    fn characters_are_taken_from_me_and_secrets_are_not() {
        let value = serde_json::json!({
            "characters": [
                {
                    "character_id": 101,
                    "character_name": "Pilot Two",
                    "corporation_id": 201,
                    "corporation_name": "Other Corp",
                    "corporation_ticker": "OTH",
                    "alliance_id": null,
                    "alliance_name": null,
                    "alliance_ticker": null,
                    "is_main": false,
                    "owner_hash": "do-not-keep"
                },
                {
                    "character_id": 100,
                    "character_name": "Pilot One",
                    "corporation_name": "Example Corp",
                    "is_main": true
                },
                {"character_id": 100, "character_name": "Pilot One", "is_main": true}
            ]
        });
        let characters = characters_from_me(&value);
        assert_eq!(characters.len(), 2);
        assert_eq!(characters[0].character_name, "Pilot One");
        assert!(characters[0].is_main);
        assert_eq!(characters[1].character_name, "Pilot Two");
        assert_eq!(
            characters[0].corporation_name.as_deref(),
            Some("Example Corp")
        );
        let raw = serde_json::to_string(&characters).unwrap();
        assert!(!raw.contains("owner_hash"));
        assert!(!raw.contains("do-not-keep"));
        assert!(characters_from_me(&serde_json::json!({})).is_empty());
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct DevFlag {
    allow_http_localhost: bool,
}

fn read_dev_flag(directory: &Path) -> bool {
    let Ok(bytes) = fs::read(directory.join("config.json")) else {
        return false;
    };
    serde_json::from_slice::<DevFlag>(&bytes)
        .map(|flag| flag.allow_http_localhost)
        .unwrap_or(false)
}

fn write_dev_flag(directory: &Path, enabled: bool) -> Result<(), CoreError> {
    let bytes = serde_json::to_vec_pretty(&serde_json::json!({
        "allowHttpLocalhost": enabled
    }))
    .map_err(|_| CoreError::msg("could not write config.json"))?;
    fs::write(directory.join("config.json"), bytes)
        .map_err(|_| CoreError::msg("could not write config.json"))
}
