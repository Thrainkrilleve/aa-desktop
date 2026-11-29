//! Module routes on the bridge (`/api/desktop/v1/modules/<id>/...`).
//!
//! The bridge lists the modules a user may use in `GET /modules`. The core
//! re-checks every descriptor, keeps a module's calls inside its own
//! namespace, and attaches the token itself. Nothing here is reachable from a
//! webview except through the shell commands that wrap it.

use crate::CoreError;
use serde::Serialize;
use serde_json::Value;
use url::Url;

pub const MAX_MODULE_SCOPES: usize = 64;
const MAX_MODULES: usize = 64;
const MAX_PATH: usize = 256;
/// Largest request body the core sends to a module route. Pilot Stats takes
/// up to 25 MiB per Gamelog.
pub const MAX_MODULE_BODY: usize = 32 * 1024 * 1024;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModuleScopeView {
    pub name: String,
    pub description: String,
    /// The current token holds this scope.
    pub granted: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModuleView {
    pub id: String,
    pub name: String,
    pub version: String,
    pub scopes: Vec<ModuleScopeView>,
    /// The user turned this module on for this server (its scopes are in the
    /// profile's scope set).
    pub enabled: bool,
}

impl ModuleView {
    pub fn scope_names(&self) -> Vec<String> {
        self.scopes.iter().map(|scope| scope.name.clone()).collect()
    }

    pub fn fully_granted(&self) -> bool {
        self.scopes.iter().all(|scope| scope.granted)
    }
}

/// What a module call sends.
#[derive(Debug, Clone)]
pub enum ModuleBody {
    None,
    Json(Value),
    /// One file as `multipart/form-data`.
    File {
        field: String,
        file_name: String,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModuleMethod {
    Get,
    Post,
    Put,
    Delete,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModuleResponse {
    pub status: u16,
    pub body: Value,
}

/// Why a module call did not produce a response the caller can use.
#[derive(Debug)]
pub enum ModuleError {
    /// No usable sign-in for this server.
    SignedOut,
    /// The module is not listed for this user, or not turned on here.
    NotEnabled,
    /// The token lacks the module's scope. Turning the module on again runs
    /// the browser consent.
    NeedsConsent,
    /// The user lacks the Alliance Auth permission the module requires.
    Forbidden,
    /// HTTP 429. Wait this many seconds.
    Throttled {
        retry_after: u64,
    },
    Other(CoreError),
}

impl std::fmt::Display for ModuleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::SignedOut => write!(f, "sign in to this server"),
            Self::NotEnabled => write!(f, "that module is not turned on for this server"),
            Self::NeedsConsent => write!(
                f,
                "this server needs you to approve the module again in the browser"
            ),
            Self::Forbidden => write!(
                f,
                "your Alliance Auth account does not have permission to use this module"
            ),
            Self::Throttled { retry_after } => {
                write!(f, "the server asked to wait {retry_after} seconds")
            }
            Self::Other(error) => write!(f, "{error}"),
        }
    }
}

impl From<CoreError> for ModuleError {
    fn from(error: CoreError) -> Self {
        Self::Other(error)
    }
}

pub fn valid_module_id(id: &str) -> bool {
    let bytes = id.as_bytes();
    (2..=32).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && !matches!(id, "bridge" | "core" | "desktop" | "generic")
}

fn valid_scope_suffix(suffix: &str) -> bool {
    let bytes = suffix.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes[0].is_ascii_lowercase()
        && bytes
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'_' | b'-'))
}

/// `desktop.<id>` or `desktop.<id>.<name>`, with a valid module id.
pub fn valid_module_scope(scope: &str) -> bool {
    module_of_scope(scope).is_some()
}

/// The module id a scope belongs to, if it is a module scope.
pub fn module_of_scope(scope: &str) -> Option<&str> {
    let rest = scope.strip_prefix("desktop.")?;
    let (id, suffix) = match rest.split_once('.') {
        Some((id, suffix)) => (id, Some(suffix)),
        None => (rest, None),
    };
    if !valid_module_id(id) {
        return None;
    }
    if let Some(suffix) = suffix {
        if !valid_scope_suffix(suffix) {
            return None;
        }
    }
    Some(id)
}

fn plain_text(value: &str, limit: usize) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.chars().count() <= limit
        && !trimmed
            .chars()
            .any(|ch| ch.is_control() || ch == '<' || ch == '>')
}

fn valid_version(value: &str) -> bool {
    let bytes = value.as_bytes();
    (1..=32).contains(&bytes.len())
        && bytes[0].is_ascii_alphanumeric()
        && bytes
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'+' | b'-'))
}

/// The `modules` list of a `GET /modules` response. A descriptor that fails a
/// check is dropped. A response from a bridge without module routes has no
/// `modules` key and gives an empty list.
pub fn parse_modules(
    bytes: &[u8],
    enabled_scopes: &[String],
) -> Result<Vec<ModuleView>, CoreError> {
    let value: Value = serde_json::from_slice(bytes)
        .map_err(|_| CoreError::msg("the app list was not valid JSON"))?;
    let Some(items) = value.get("modules").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    let mut modules: Vec<ModuleView> = Vec::new();
    for item in items.iter().take(MAX_MODULES) {
        let Some(module) = one_module(item, enabled_scopes) else {
            continue;
        };
        if modules.iter().any(|existing| existing.id == module.id) {
            continue;
        }
        modules.push(module);
    }
    modules.sort_by(|left, right| left.id.cmp(&right.id));
    Ok(modules)
}

fn one_module(item: &Value, enabled_scopes: &[String]) -> Option<ModuleView> {
    let id = item.get("id")?.as_str()?;
    let name = item.get("name")?.as_str()?;
    let version = item.get("version")?.as_str()?;
    let path = item.get("path")?.as_str()?;
    if !valid_module_id(id) || !plain_text(name, 64) || !valid_version(version) {
        return None;
    }
    if path != format!("modules/{id}/") {
        return None;
    }
    let mut scopes = Vec::new();
    for scope in item.get("scopes")?.as_array()? {
        let scope_name = scope.get("name")?.as_str()?;
        let description = scope.get("description")?.as_str()?;
        let granted = scope.get("granted")?.as_bool()?;
        if module_of_scope(scope_name) != Some(id) || !plain_text(description, 200) {
            return None;
        }
        scopes.push(ModuleScopeView {
            name: scope_name.to_string(),
            description: description.trim().to_string(),
            granted,
        });
    }
    if scopes.is_empty() || scopes.len() > 16 {
        return None;
    }
    let enabled = scopes
        .iter()
        .all(|scope| enabled_scopes.iter().any(|on| on == &scope.name));
    Some(ModuleView {
        id: id.to_string(),
        name: name.trim().to_string(),
        version: version.to_string(),
        scopes,
        enabled,
    })
}

/// The URL for `path` inside module `id`'s namespace on `base`.
///
/// `path` is relative to `modules/<id>/`: plain segments of
/// `[A-Za-z0-9._~-]`, no `.` or `..` segment, no empty segment, no
/// percent-encoding, query, fragment or backslash. The joined URL is checked
/// again to be on `base`'s origin and under the namespace.
pub fn module_url(base: &Url, id: &str, path: &str) -> Result<Url, CoreError> {
    if !valid_module_id(id) {
        return Err(CoreError::msg("that module id is not valid"));
    }
    if path.is_empty() || path.len() > MAX_PATH {
        return Err(CoreError::msg("that module path is not valid"));
    }
    for segment in path.split('/') {
        let ok = !segment.is_empty()
            && segment != "."
            && segment != ".."
            && segment
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'~' | b'-'));
        if !ok {
            return Err(CoreError::msg("that module path is not valid"));
        }
    }
    let prefix = format!("/api/desktop/v1/modules/{id}/");
    let url = base
        .join(&format!("{prefix}{path}"))
        .map_err(|_| CoreError::msg("that module path is not valid"))?;
    let same_origin = url.scheme() == base.scheme()
        && url.host_str() == base.host_str()
        && url.port_or_known_default() == base.port_or_known_default();
    if !same_origin
        || !url.path().starts_with(&prefix)
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(CoreError::msg("that module path is not valid"));
    }
    Ok(url)
}

/// `module_url` plus a query the core built itself.
///
/// Keys are short lowercase names. Values are short ASCII tokens (letters,
/// digits, comma, underscore, hyphen) or empty. The path itself still cannot
/// carry a query.
pub fn module_url_query(
    base: &Url,
    id: &str,
    path: &str,
    query: &[(&str, &str)],
) -> Result<Url, CoreError> {
    let mut url = module_url(base, id, path)?;
    if query.is_empty() {
        return Ok(url);
    }
    if query.len() > 8 {
        return Err(CoreError::msg("that module query is not valid"));
    }
    {
        let mut pairs = url.query_pairs_mut();
        for (key, value) in query {
            if !valid_query_key(key) || !valid_query_value(value) {
                return Err(CoreError::msg("that module query is not valid"));
            }
            pairs.append_pair(key, value);
        }
    }
    Ok(url)
}

fn valid_query_key(key: &str) -> bool {
    let bytes = key.as_bytes();
    (1..=24).contains(&bytes.len()) && bytes.iter().all(|b| b.is_ascii_lowercase() || *b == b'_')
}

fn valid_query_value(value: &str) -> bool {
    value.len() <= 64
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b',' | b'_' | b'-'))
}

/// `Retry-After` in seconds, from a header value. Defaults to 60 and is
/// capped to one hour; HTTP-date values fall back to the default.
pub fn retry_after_seconds(header: Option<&str>) -> u64 {
    header
        .and_then(|value| value.trim().parse::<u64>().ok())
        .unwrap_or(60)
        .clamp(1, 3600)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base() -> Url {
        Url::parse("https://auth.example.com").unwrap()
    }

    #[test]
    fn module_scopes_belong_to_their_module() {
        assert_eq!(
            module_of_scope("desktop.pilotstats.upload"),
            Some("pilotstats")
        );
        assert_eq!(module_of_scope("desktop.example"), Some("example"));
        assert_eq!(
            module_of_scope("desktop.pilot-stats.read_all"),
            Some("pilot-stats")
        );
        for bad in [
            "desktop.core",
            "desktop.core.read",
            "desktop.generic.read",
            "openid",
            "desktop.",
            "desktop.x",
            "desktop.Pilot.upload",
            "desktop.pilotstats.",
            "desktop.pilotstats.up.load",
            "desktop.pilotstats.Upload",
            "desktop.pilotstats.up load",
        ] {
            assert_eq!(module_of_scope(bad), None, "{bad}");
        }
    }

    #[test]
    fn module_urls_stay_in_the_namespace() {
        let url = module_url(&base(), "pilotstats", "upload").unwrap();
        assert_eq!(
            url.as_str(),
            "https://auth.example.com/api/desktop/v1/modules/pilotstats/upload"
        );
        assert!(module_url(&base(), "pilotstats", "a/b-c.d_e~f").is_ok());
        for bad in [
            "",
            "../me",
            "upload/../../me",
            "./upload",
            "upload/",
            "/upload",
            "//evil.example.com/x",
            "upload?x=1",
            "upload#x",
            "%2e%2e/me",
            "up%2Fload",
            "..\\me",
            "https://evil.example.com/",
            "up load",
        ] {
            assert!(module_url(&base(), "pilotstats", bad).is_err(), "{bad}");
        }
        assert!(module_url(&base(), "core", "x").is_err());
        assert!(module_url(&base(), "../x", "y").is_err());
        assert!(module_url(&base(), "pilotstats", &"a".repeat(300)).is_err());
        let queried = module_url_query(
            &base(),
            "pilotstats",
            "leaderboard",
            &[("range", "7d"), ("sort", "damage_out"), ("ids", "1,2")],
        )
        .unwrap();
        assert_eq!(
            queried.as_str(),
            "https://auth.example.com/api/desktop/v1/modules/pilotstats/leaderboard?range=7d&sort=damage_out&ids=1%2C2"
        );
        assert!(module_url_query(&base(), "pilotstats", "leaderboard?x=1", &[]).is_err());
        assert!(
            module_url_query(&base(), "pilotstats", "leaderboard", &[("Range", "7d")]).is_err()
        );
        assert!(
            module_url_query(&base(), "pilotstats", "leaderboard", &[("range", "7d 1")]).is_err()
        );
        assert!(module_url_query(
            &base(),
            "pilotstats",
            "leaderboard",
            &[("range", "https://evil.example.com")]
        )
        .is_err());
    }

    #[test]
    fn parse_keeps_good_modules_and_drops_bad_ones() {
        let body = json!({
            "links": [],
            "packages": [],
            "modules": [
                {"id": "pilotstats", "name": "Pilot Stats", "version": "0.2.0",
                 "path": "modules/pilotstats/",
                 "scopes": [{"name": "desktop.pilotstats.upload", "description": "Upload logs.", "granted": true}]},
                {"id": "thief", "name": "Thief", "version": "1.0.0", "path": "modules/thief/",
                 "scopes": [{"name": "desktop.core", "description": "Core.", "granted": true}]},
                {"id": "wrongpath", "name": "Wrong", "version": "1.0.0", "path": "modules/other/",
                 "scopes": [{"name": "desktop.wrongpath.read", "description": "Read.", "granted": false}]},
                {"id": "html", "name": "<b>x</b>", "version": "1.0.0", "path": "modules/html/",
                 "scopes": [{"name": "desktop.html.read", "description": "Read.", "granted": false}]},
                {"id": "noscope", "name": "None", "version": "1.0.0", "path": "modules/noscope/", "scopes": []}
            ]
        });
        let bytes = serde_json::to_vec(&body).unwrap();
        let modules = parse_modules(&bytes, &["desktop.pilotstats.upload".to_string()]).unwrap();
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].id, "pilotstats");
        assert!(modules[0].enabled);
        assert!(modules[0].fully_granted());
        let off = parse_modules(&bytes, &[]).unwrap();
        assert!(!off[0].enabled);
    }

    #[test]
    fn an_older_bridge_has_no_modules() {
        let bytes = br#"{"links": [], "packages": []}"#;
        assert!(parse_modules(bytes, &[]).unwrap().is_empty());
    }

    #[test]
    fn retry_after_is_bounded() {
        assert_eq!(retry_after_seconds(Some("17")), 17);
        assert_eq!(retry_after_seconds(Some("0")), 1);
        assert_eq!(retry_after_seconds(Some("999999")), 3600);
        assert_eq!(
            retry_after_seconds(Some("Wed, 21 Oct 2026 07:28:00 GMT")),
            60
        );
        assert_eq!(retry_after_seconds(None), 60);
    }
}
