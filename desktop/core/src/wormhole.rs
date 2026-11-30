//! Optional wormhole-chain list.
//!
//! The base URL is whatever the user typed. Nothing here names a chain
//! provider. The token stays in the OS keychain and is not written next to
//! the URL. A bad answer leaves the previous jumps in place.

use crate::keychain::{KeychainError, RefreshTokenStore};
use crate::CoreError;
use serde::{Deserialize, Serialize};
use url::Url;

/// Keychain account for the optional chain token. It is a version-4 UUID so
/// the same refresh-token store accepts it.
pub const WORMHOLE_ACCOUNT: &str = "00000000-0000-4000-8000-00000000a011";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct WormholeConfig {
    pub enabled: bool,
    pub base_url: String,
}

impl Default for WormholeConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            base_url: String::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WormholeJump {
    pub from_name: String,
    pub to_name: String,
    pub name: String,
}

pub fn chain_endpoint(base: &str) -> Result<Url, CoreError> {
    let trimmed = base.trim();
    if trimmed.is_empty() {
        return Err(CoreError::msg("enter the chain server URL"));
    }
    let parsed = Url::parse(trimmed).map_err(|_| CoreError::msg("that chain URL is not valid"))?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(CoreError::msg(
            "the chain URL cannot contain a username or password",
        ));
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        return Err(CoreError::msg(
            "the chain URL cannot contain a query or a fragment",
        ));
    }
    let host = parsed
        .host_str()
        .ok_or_else(|| CoreError::msg("the chain URL needs a host"))?;
    match parsed.scheme() {
        "https" => {}
        "http" if is_loopback(host) => {}
        "http" => {
            return Err(CoreError::msg(
                "a chain server must use https, or http on this computer",
            ));
        }
        _ => return Err(CoreError::msg("a chain server must use https")),
    }
    let mut url = parsed;
    let path = url.path().trim_end_matches('/');
    let next = if path.is_empty() {
        "/chains".to_string()
    } else {
        format!("{path}/chains")
    };
    url.set_path(&next);
    Ok(url)
}

pub async fn fetch_chains(url: &Url, token: Option<&str>) -> Result<Vec<WormholeJump>, CoreError> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(12))
        .user_agent("aa-desktop/0.5.0 (wormhole-chains)")
        .build()
        .map_err(|_| CoreError::msg("the chain server is offline"))?;
    let mut request = client.get(url.clone());
    if let Some(token) = token {
        request = request.bearer_auth(token);
    }
    let response = request
        .send()
        .await
        .map_err(|_| CoreError::msg("the chain server is offline"))?;
    let status = response.status();
    if status.as_u16() == 401 || status.as_u16() == 403 {
        return Err(CoreError::msg("the chain server refused the token"));
    }
    if !status.is_success() {
        return Err(CoreError::msg("the chain server is offline"));
    }
    let bytes = response
        .bytes()
        .await
        .map_err(|_| CoreError::msg("the chain server is offline"))?;
    parse_chains(&bytes)
}

pub fn parse_chains(body: &[u8]) -> Result<Vec<WormholeJump>, CoreError> {
    if body.len() > 512 * 1024 {
        return Err(CoreError::msg("the chain list is too large"));
    }
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|_| CoreError::msg("the chain list could not be read"))?;
    let mut jumps = Vec::new();
    if let Some(rows) = value.get("jumps").and_then(|item| item.as_array()) {
        push_jumps(&mut jumps, rows, "");
    }
    if let Some(chains) = value.get("chains").and_then(|item| item.as_array()) {
        for chain in chains {
            let name = chain
                .get("name")
                .and_then(|item| item.as_str())
                .unwrap_or("");
            if let Some(rows) = chain.get("jumps").and_then(|item| item.as_array()) {
                push_jumps(&mut jumps, rows, name);
            }
        }
    }
    if jumps.is_empty() && value.get("jumps").is_none() && value.get("chains").is_none() {
        return Err(CoreError::msg("the chain list could not be read"));
    }
    Ok(jumps)
}

pub fn set_chain_token(store: &impl RefreshTokenStore, token: &str) -> Result<(), CoreError> {
    let token = token.trim();
    if token.is_empty() {
        return clear_chain_token(store);
    }
    if token.len() > 4096 || token.chars().any(char::is_whitespace) {
        return Err(CoreError::msg("that chain token cannot be stored"));
    }
    store.set(WORMHOLE_ACCOUNT, token).map_err(token_error)
}

pub fn clear_chain_token(store: &impl RefreshTokenStore) -> Result<(), CoreError> {
    store.delete(WORMHOLE_ACCOUNT).map_err(token_error)
}

pub fn chain_token(store: &impl RefreshTokenStore) -> Result<Option<String>, CoreError> {
    store.get(WORMHOLE_ACCOUNT).map_err(token_error)
}

fn push_jumps(out: &mut Vec<WormholeJump>, rows: &[serde_json::Value], chain: &str) {
    for row in rows {
        let Some(from) = text_field(row, "from").or_else(|| text_field(row, "fromSystem")) else {
            continue;
        };
        let Some(to) = text_field(row, "to").or_else(|| text_field(row, "toSystem")) else {
            continue;
        };
        if from.is_empty() || to.is_empty() {
            continue;
        }
        let name = text_field(row, "name").unwrap_or_else(|| chain.to_string());
        out.push(WormholeJump {
            from_name: from,
            to_name: to,
            name,
        });
    }
}

fn text_field(row: &serde_json::Value, key: &str) -> Option<String> {
    row.get(key)
        .and_then(|item| item.as_str())
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn is_loopback(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']);
    host == "127.0.0.1" || host == "::1" || host.eq_ignore_ascii_case("localhost")
}

fn token_error(error: KeychainError) -> CoreError {
    match error {
        KeychainError::Unavailable => {
            CoreError::msg("the OS keychain is not available, so the chain token was not stored")
        }
        KeychainError::Failed(_) => {
            CoreError::msg("the OS keychain could not store the chain token")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keychain::RefreshTokenStore;
    use std::sync::Mutex;

    struct Mem(Mutex<Option<String>>);

    impl RefreshTokenStore for Mem {
        fn get(&self, profile_id: &str) -> Result<Option<String>, KeychainError> {
            assert_eq!(profile_id, WORMHOLE_ACCOUNT);
            Ok(self.0.lock().expect("token").clone())
        }

        fn set(&self, profile_id: &str, token: &str) -> Result<(), KeychainError> {
            assert_eq!(profile_id, WORMHOLE_ACCOUNT);
            *self.0.lock().expect("token") = Some(token.to_string());
            Ok(())
        }

        fn delete(&self, profile_id: &str) -> Result<(), KeychainError> {
            assert_eq!(profile_id, WORMHOLE_ACCOUNT);
            *self.0.lock().expect("token") = None;
            Ok(())
        }
    }

    #[test]
    fn the_chain_url_gains_a_chains_path_and_rejects_secrets_in_the_url() {
        let url = chain_endpoint("https://chains.example.com").unwrap();
        assert_eq!(url.as_str(), "https://chains.example.com/chains");
        let nested = chain_endpoint("https://chains.example.com/hook").unwrap();
        assert_eq!(nested.as_str(), "https://chains.example.com/hook/chains");
        assert!(chain_endpoint("https://user:secret@chains.example.com").is_err());
        assert!(chain_endpoint("http://chains.example.com").is_err());
        assert!(chain_endpoint("http://127.0.0.1:8080").is_ok());
    }

    #[test]
    fn chain_json_reads_jumps_and_the_token_stays_in_the_store() {
        let body = br#"{"chains":[{"name":"Example","jumps":[{"from":"Jita","to":"Perimeter"},{"from":"","to":"Amarr"}]}]}"#;
        let jumps = parse_chains(body).unwrap();
        assert_eq!(jumps.len(), 1);
        assert_eq!(jumps[0].from_name, "Jita");
        assert_eq!(jumps[0].name, "Example");
        assert!(parse_chains(br#"{"other":true}"#).is_err());

        let store = Mem(Mutex::new(None));
        set_chain_token(&store, "example-chain-token").unwrap();
        assert_eq!(
            chain_token(&store).unwrap().as_deref(),
            Some("example-chain-token")
        );
        clear_chain_token(&store).unwrap();
        assert!(chain_token(&store).unwrap().is_none());
        let config = serde_json::to_string(&WormholeConfig::default()).unwrap();
        assert!(!config.contains("token"));
    }
}
