//! Server URL rules.
//!
//! HTTPS only. `http://127.0.0.1`, `http://[::1]`, `http://localhost`, and
//! `http://<name>.localhost` are accepted only while the development-server
//! switch is on. The switch is off by default. A `.localhost` name (RFC 6761
//! reserves it for loopback) is used only while every address it resolves to
//! is a loopback address; see [`dev_host_is_loopback`]. There is no "ignore
//! certificate" option; TLS failures surface as connection errors from the
//! HTTP client.

use crate::CoreError;
use idna::domain_to_unicode;
use std::net::IpAddr;
use unicode_script::{Script, UnicodeScript};
use url::Url;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerOrigin {
    pub base_url: String,
    pub host_unicode: String,
    pub host_ascii: String,
    pub mixed_script: bool,
    pub development: bool,
}

pub fn parse_server_url(
    input: &str,
    allow_http_localhost: bool,
) -> Result<ServerOrigin, CoreError> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err(CoreError::msg("enter the Alliance Auth URL"));
    }
    let parsed = Url::parse(trimmed).map_err(|_| CoreError::msg("that URL is not valid"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::msg(
            "the server URL cannot contain a username or password",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::msg(
            "the server URL cannot contain a query or a fragment",
        ));
    }
    let path = parsed.path();
    if path != "/" && !path.is_empty() {
        return Err(CoreError::msg(
            "use the server origin, for example https://auth.example.com",
        ));
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| CoreError::msg("the server URL needs a host"))?
        .to_string();
    if host.is_empty() || host.contains('@') {
        return Err(CoreError::msg("the server URL needs a host"));
    }

    let development = match parsed.scheme() {
        "https" => false,
        "http" if allow_http_localhost && is_dev_host(&host) => true,
        "http" if is_dev_host(&host) => {
            return Err(CoreError::msg(
                "http is only allowed for localhost when development servers are enabled",
            ));
        }
        "http" => {
            return Err(CoreError::msg(
                "Alliance Auth servers must use https. http is limited to localhost in development",
            ));
        }
        _ => {
            return Err(CoreError::msg("Alliance Auth servers must use https"));
        }
    };

    let bare = host.trim_start_matches('[').trim_end_matches(']');
    let (unicode, ascii) = if bare.parse::<IpAddr>().is_ok() {
        (bare.to_string(), host.to_ascii_lowercase())
    } else {
        let (unicode, errors) = domain_to_unicode(&host);
        if errors.is_err() {
            return Err(CoreError::msg("that host name is not valid"));
        }
        (unicode, host.to_ascii_lowercase())
    };
    let mut base = Url::parse(&format!("{}://{}", parsed.scheme(), ascii))
        .map_err(|_| CoreError::msg("that URL is not valid"))?;
    if let Some(port) = parsed.port() {
        base.set_port(Some(port))
            .map_err(|_| CoreError::msg("that port is not valid"))?;
    }
    // Url::to_string adds a trailing slash for origins with an empty path.
    let base_url = base.as_str().trim_end_matches('/').to_string();

    Ok(ServerOrigin {
        base_url,
        host_unicode: unicode.clone(),
        host_ascii: ascii,
        mixed_script: mixed_script(&unicode),
        development,
    })
}

fn is_dev_host(host: &str) -> bool {
    if host.eq_ignore_ascii_case("localhost") || is_localhost_name(host) {
        return true;
    }
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    match bare.parse::<IpAddr>() {
        Ok(IpAddr::V4(ip)) => ip.octets() == [127, 0, 0, 1],
        Ok(IpAddr::V6(ip)) => ip.is_loopback(),
        Err(_) => false,
    }
}

/// `<labels>.localhost`, letters, digits and hyphens only.
fn is_localhost_name(host: &str) -> bool {
    let lower = host.to_ascii_lowercase();
    let Some(prefix) = lower.strip_suffix(".localhost") else {
        return false;
    };
    !prefix.is_empty()
        && lower.len() <= 253
        && prefix.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

/// For a development server: `true` when `host` is a loopback address, or
/// `localhost`, or a `.localhost` name whose every resolved address is a
/// loopback address. A `.localhost` name that does not resolve, or resolves
/// to anything else, is refused.
pub fn dev_host_is_loopback(host: &str, port: u16) -> bool {
    use std::net::ToSocketAddrs;

    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<IpAddr>() {
        return ip.is_loopback();
    }
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if !is_localhost_name(host) {
        return false;
    }
    match (bare, port).to_socket_addrs() {
        Ok(addresses) => {
            let addresses: Vec<_> = addresses.collect();
            !addresses.is_empty() && addresses.iter().all(|address| address.ip().is_loopback())
        }
        Err(_) => false,
    }
}

fn mixed_script(host: &str) -> bool {
    host.split('.').any(|label| {
        let mut scripts = Vec::new();
        for ch in label.chars() {
            let script = ch.script();
            if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
                continue;
            }
            if !scripts.contains(&script) {
                scripts.push(script);
            }
        }
        scripts.len() > 1
    })
}

/// Alliance Auth's admin site. The shell opens only this path, in the system browser.
pub const ADMIN_PATH: &str = "/admin/";

pub fn same_origin(left: &Url, right: &Url) -> bool {
    left.scheme() == right.scheme() && left.host() == right.host() && left.port() == right.port()
}

pub fn resolve_app_path(base: &Url, path: &str) -> Result<Url, CoreError> {
    if !path.starts_with('/')
        || path.starts_with("//")
        || path.contains('\\')
        || path.contains("://")
        || path.contains('\0')
        || path.contains('@')
    {
        return Err(CoreError::msg("the app path from the server was rejected"));
    }
    let joined = base
        .join(path)
        .map_err(|_| CoreError::msg("the app path from the server was rejected"))?;
    if !same_origin(&joined, base) {
        return Err(CoreError::msg("the app path left the server origin"));
    }
    Ok(joined)
}

#[cfg(test)]
mod tests {
    use super::{dev_host_is_loopback, parse_server_url, resolve_app_path};
    use url::Url;

    #[test]
    fn accepts_https_and_records_both_host_forms() {
        let origin = parse_server_url("https://auth.example.com/ ", false).unwrap();
        assert_eq!(origin.base_url, "https://auth.example.com");
        assert!(!origin.development);
        assert_eq!(origin.host_ascii, "auth.example.com");
    }

    #[test]
    fn rejects_http_until_the_development_switch_is_on() {
        let denied = parse_server_url("http://127.0.0.1:8000", false);
        assert!(denied.is_err());
        let allowed = parse_server_url("http://127.0.0.1:8000", true).unwrap();
        assert!(allowed.development);
        assert_eq!(allowed.base_url, "http://127.0.0.1:8000");
        assert!(parse_server_url("http://localhost", true).is_ok());
        assert!(parse_server_url("http://[::1]:8000", true).is_ok());
    }

    #[test]
    fn development_switch_does_not_allow_other_hosts() {
        assert!(parse_server_url("http://auth.example.com", true).is_err());
        assert!(parse_server_url("http://127.0.0.1.example.com", true).is_err());
        assert!(parse_server_url("http://8.8.8.8", true).is_err());
        assert!(parse_server_url("http://auth.localhost.example.com", true).is_err());
        assert!(parse_server_url("http://-auth.localhost", true).is_err());
        assert!(parse_server_url("http://.localhost", true).is_err());
    }

    #[test]
    fn localhost_names_are_development_servers() {
        assert!(parse_server_url("http://auth.example.localhost", false).is_err());
        let origin = parse_server_url("http://auth.example.localhost:8000", true).unwrap();
        assert!(origin.development);
        assert_eq!(origin.base_url, "http://auth.example.localhost:8000");
    }

    #[test]
    fn only_loopback_addresses_pass_the_resolution_check() {
        assert!(dev_host_is_loopback("127.0.0.1", 80));
        assert!(dev_host_is_loopback("[::1]", 80));
        assert!(dev_host_is_loopback("localhost", 80));
        assert!(!dev_host_is_loopback("192.0.2.10", 80));
        assert!(!dev_host_is_loopback("auth.example.com", 80));
        // Not resolvable: refused rather than assumed to be loopback.
        assert!(!dev_host_is_loopback(
            "no-such-host-for-aa-desktop-tests.invalid",
            80
        ));
    }

    #[test]
    fn rejects_credentials_paths_and_non_https_schemes() {
        assert!(parse_server_url("https://user:pw@auth.example.com", false).is_err());
        assert!(parse_server_url("https://auth.example.com/dashboard", false).is_err());
        assert!(parse_server_url("https://auth.example.com/?next=/", false).is_err());
        assert!(parse_server_url("file:///etc/passwd", false).is_err());
        assert!(parse_server_url("javascript:alert(1)", true).is_err());
    }

    #[test]
    fn warns_on_mixed_script_labels() {
        let origin = parse_server_url("https://\u{0440}aypal.example.com", false).unwrap();
        assert!(origin.mixed_script);
    }

    #[test]
    fn app_paths_stay_on_the_server_origin() {
        let base = Url::parse("https://auth.example.com").unwrap();
        let ok = resolve_app_path(&base, "/timers/").unwrap();
        assert_eq!(ok.as_str(), "https://auth.example.com/timers/");
        assert!(resolve_app_path(&base, "//evil.example/phish").is_err());
        assert!(resolve_app_path(&base, "https://auth.example.com/timers/").is_err());
        assert!(resolve_app_path(&base, "/\\evil").is_err());
        let admin = resolve_app_path(&base, super::ADMIN_PATH).unwrap();
        assert_eq!(admin.as_str(), "https://auth.example.com/admin/");
    }
}
