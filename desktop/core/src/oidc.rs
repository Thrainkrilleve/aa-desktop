//! OIDC authorization code + PKCE.
//!
//! ID tokens are checked as RS256 against the server JWKS. The issuer,
//! audience, expiry, and nonce are checked. `none` and any other algorithm
//! are rejected.

use crate::http::{self, DISCOVERY_LIMIT};
use crate::pkce::{self, constant_time_eq, CHALLENGE_METHOD};
use crate::url_policy::same_origin;
use crate::CoreError;
use jsonwebtoken::{decode, decode_header, Algorithm, DecodingKey, Validation};
use reqwest::{Client, StatusCode};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashSet;
use url::Url;

const LOGIN_SCOPE: &str = "openid profile offline_access desktop.core";

#[derive(Debug, Clone)]
pub struct Discovered {
    pub client_id: String,
    /// Scope names in the server's discovery catalogue. Module scopes the
    /// server no longer lists are left out of sign-in, so a removed module
    /// cannot make the authorize request fail.
    pub scopes: HashSet<String>,
    pub site_name: Option<String>,
    pub authorize: Url,
    pub token: Url,
    pub jwks: Url,
    pub issuer: String,
    pub me: Url,
    pub modules: Url,
    pub revoke: Url,
}

#[derive(Debug, Clone)]
pub struct PendingLogin {
    pub verifier: String,
    pub state: String,
    pub nonce: String,
    pub redirect_uri: String,
    pub authorize_url: Url,
}

#[derive(Debug, Clone)]
pub struct TokenSet {
    pub access_token: String,
    pub refresh_token: Option<String>,
    pub expires_in: u64,
    pub id_token: Option<String>,
}

#[derive(Debug)]
pub enum TokenError {
    InvalidGrant,
    Other(CoreError),
}

pub async fn discover(http: &Client, base: &Url) -> Result<Discovered, CoreError> {
    let discovery_url = join(base, "/api/desktop/v1/discovery")?;
    let document = http::get_bytes(http, &discovery_url, DISCOVERY_LIMIT).await?;
    let bridge: BridgeDiscovery = serde_json::from_slice(&document)
        .map_err(|_| CoreError::msg("the server discovery document was not valid"))?;
    if bridge.signature_enforced {
        return Err(CoreError::msg(
            "this server requires publisher-key verification, which this version does not implement",
        ));
    }
    if bridge.api_version != 1 {
        return Err(CoreError::msg(
            "this server's desktop API version is not supported",
        ));
    }
    let client_id = bridge
        .client_id
        .filter(|value| valid_client_id(value))
        .ok_or_else(|| {
            CoreError::msg(
                "the server has no AA Desktop OIDC client id. Set AA_DESKTOP_OIDC_CLIENT_ID on Alliance Auth",
            )
        })?;
    check_path(&bridge.issuer_path)?;
    let metadata_url = join(
        base,
        &format!(
            "{}/.well-known/openid-configuration",
            bridge.issuer_path.trim_end_matches('/')
        ),
    )?;
    // Alliance Auth's OIDC provider serves the document at the path with a
    // trailing slash and redirects the spec form to it. Redirects stay
    // refused; the same-origin slash form is tried instead.
    let metadata_bytes = match http::get_bytes(http, &metadata_url, DISCOVERY_LIMIT).await {
        Ok(bytes) => bytes,
        Err(first) => {
            let mut with_slash = metadata_url.clone();
            with_slash.set_path(&format!("{}/", metadata_url.path()));
            http::get_bytes(http, &with_slash, DISCOVERY_LIMIT)
                .await
                .map_err(|_| first)?
        }
    };
    let metadata: OidcMetadata = serde_json::from_slice(&metadata_bytes)
        .map_err(|_| CoreError::msg("the OpenID configuration was not valid"))?;
    let authorize = same_origin_url(base, &metadata.authorization_endpoint)?;
    let token = same_origin_url(base, &metadata.token_endpoint)?;
    let jwks = same_origin_url(base, &metadata.jwks_uri)?;
    let issuer_url = Url::parse(&metadata.issuer)
        .map_err(|_| CoreError::msg("the OpenID issuer was not valid"))?;
    if !same_origin(&issuer_url, base) {
        return Err(CoreError::msg("the OpenID issuer is not this server"));
    }
    let scopes = bridge
        .scopes
        .iter()
        .map(|scope| scope.name.clone())
        .filter(|name| name.len() <= 100)
        .collect();
    Ok(Discovered {
        client_id,
        site_name: clean_site_name(bridge.site_name),
        scopes,
        authorize,
        token,
        jwks,
        issuer: metadata.issuer,
        me: join(base, "/api/desktop/v1/me")?,
        modules: join(base, "/api/desktop/v1/modules")?,
        revoke: join(base, "/o/revoke_token/")?,
    })
}

/// The scope string for sign-in: the base scopes plus each module scope the
/// user turned on that the server still lists, sorted.
pub fn login_scope(discovered: &Discovered, module_scopes: &[String]) -> String {
    let mut extra: Vec<&str> = module_scopes
        .iter()
        .map(String::as_str)
        .filter(|scope| crate::modules::valid_module_scope(scope))
        .filter(|scope| discovered.scopes.contains(*scope))
        .collect();
    extra.sort_unstable();
    extra.dedup();
    let mut scope = LOGIN_SCOPE.to_string();
    for name in extra {
        scope.push(' ');
        scope.push_str(name);
    }
    scope
}

pub fn start_login(discovered: &Discovered, redirect_uri: &str, scope: &str) -> PendingLogin {
    let verifier = pkce::new_verifier();
    let challenge = pkce::code_challenge_s256(&verifier);
    let state = pkce::new_opaque();
    let nonce = pkce::new_opaque();
    let mut authorize_url = discovered.authorize.clone();
    {
        let mut query = authorize_url.query_pairs_mut();
        query.append_pair("response_type", "code");
        query.append_pair("client_id", &discovered.client_id);
        query.append_pair("redirect_uri", redirect_uri);
        query.append_pair("scope", scope);
        query.append_pair("state", &state);
        query.append_pair("nonce", &nonce);
        query.append_pair("code_challenge", &challenge);
        query.append_pair("code_challenge_method", CHALLENGE_METHOD);
        query.append_pair("prompt", "select_account");
    }
    PendingLogin {
        verifier,
        state,
        nonce,
        redirect_uri: redirect_uri.to_string(),
        authorize_url,
    }
}

pub async fn exchange_code(
    http: &Client,
    discovered: &Discovered,
    pending: &PendingLogin,
    code: &str,
) -> Result<TokenSet, TokenError> {
    let form = [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("redirect_uri", pending.redirect_uri.as_str()),
        ("client_id", discovered.client_id.as_str()),
        ("code_verifier", pending.verifier.as_str()),
    ];
    post_token(http, &discovered.token, &form).await
}

pub async fn refresh_tokens(
    http: &Client,
    discovered: &Discovered,
    refresh_token: &str,
) -> Result<TokenSet, TokenError> {
    let form = [
        ("grant_type", "refresh_token"),
        ("refresh_token", refresh_token),
        ("client_id", discovered.client_id.as_str()),
    ];
    post_token(http, &discovered.token, &form).await
}

pub async fn revoke(
    http: &Client,
    discovered: &Discovered,
    refresh_token: &str,
) -> Result<(), CoreError> {
    let form = [
        ("token", refresh_token),
        ("token_type_hint", "refresh_token"),
        ("client_id", discovered.client_id.as_str()),
    ];
    // Best effort. Sign-out still deletes the local token when this fails.
    let _ = http::send_form(http, &discovered.revoke, &form, None, DISCOVERY_LIMIT).await;
    Ok(())
}

async fn post_token(
    http: &Client,
    url: &Url,
    form: &[(&str, &str)],
) -> Result<TokenSet, TokenError> {
    let (status, body) = http::send_form(http, url, form, None, DISCOVERY_LIMIT)
        .await
        .map_err(TokenError::Other)?;
    let value: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);
    if status == StatusCode::BAD_REQUEST {
        if value.get("error").and_then(Value::as_str) == Some("invalid_grant") {
            return Err(TokenError::InvalidGrant);
        }
        return Err(TokenError::Other(CoreError::msg(
            "the token request was rejected",
        )));
    }
    if !status.is_success() {
        return Err(TokenError::Other(CoreError::msg(
            "the token endpoint did not accept the request",
        )));
    }
    let token_type = value
        .get("token_type")
        .and_then(Value::as_str)
        .unwrap_or("");
    if !token_type.eq_ignore_ascii_case("bearer") {
        return Err(TokenError::Other(CoreError::msg(
            "the token response was not a bearer token",
        )));
    }
    let access_token = string_field(&value, "access_token").map_err(TokenError::Other)?;
    if !valid_token(&access_token) {
        return Err(TokenError::Other(CoreError::msg(
            "the access token was rejected",
        )));
    }
    let refresh_token = match value.get("refresh_token").and_then(Value::as_str) {
        Some(token) if valid_token(token) => Some(token.to_string()),
        Some(_) => {
            return Err(TokenError::Other(CoreError::msg(
                "the refresh token was rejected",
            )))
        }
        None => None,
    };
    let expires_in = value
        .get("expires_in")
        .and_then(Value::as_u64)
        .unwrap_or(60)
        .clamp(1, 3600);
    let id_token = value
        .get("id_token")
        .and_then(Value::as_str)
        .map(str::to_string);
    Ok(TokenSet {
        access_token,
        refresh_token,
        expires_in,
        id_token,
    })
}

pub fn validate_id_token(
    token: &str,
    jwks_json: &[u8],
    issuer: &str,
    client_id: &str,
    expected_nonce: Option<&str>,
) -> Result<(), CoreError> {
    let header = decode_header(token).map_err(|_| CoreError::msg("the ID token was not a JWT"))?;
    if header.alg != Algorithm::RS256 {
        return Err(CoreError::msg("the ID token must use RS256"));
    }
    let kid = header
        .kid
        .ok_or_else(|| CoreError::msg("the ID token is missing a key id"))?;
    let jwks: Jwks = serde_json::from_slice(jwks_json)
        .map_err(|_| CoreError::msg("the server key set was not valid"))?;
    let key = jwks
        .keys
        .into_iter()
        .find(|key| key.kid.as_deref() == Some(kid.as_str()) && key.kty == "RSA")
        .ok_or_else(|| CoreError::msg("the ID token key is not in the server key set"))?;
    if key.alg.as_deref().is_some_and(|alg| alg != "RS256") {
        return Err(CoreError::msg("the server key is not RS256"));
    }
    let (Some(n), Some(e)) = (key.n, key.e) else {
        return Err(CoreError::msg("the server key is incomplete"));
    };
    let decoding = DecodingKey::from_rsa_components(&n, &e)
        .map_err(|_| CoreError::msg("the server key could not be used"))?;
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[issuer]);
    validation.set_audience(&[client_id]);
    validation.leeway = 60;
    validation.validate_exp = true;
    validation.validate_nbf = true;
    validation.required_spec_claims =
        HashSet::from(["exp".to_string(), "iss".to_string(), "aud".to_string()]);
    let data = decode::<IdClaims>(token, &decoding, &validation)
        .map_err(|_| CoreError::msg("the ID token failed validation"))?;
    if let Some(expected) = expected_nonce {
        let Some(nonce) = data.claims.nonce else {
            return Err(CoreError::msg("the ID token is missing a nonce"));
        };
        if !constant_time_eq(&nonce, expected) {
            return Err(CoreError::msg("the ID token nonce did not match"));
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize)]
struct BridgeDiscovery {
    api_version: u32,
    #[serde(default)]
    scopes: Vec<DiscoveryScope>,
    client_id: Option<String>,
    #[serde(default)]
    site_name: Option<String>,
    issuer_path: String,
    #[allow(dead_code)]
    authorization_endpoint_path: String,
    #[allow(dead_code)]
    token_endpoint_path: String,
    #[allow(dead_code)]
    jwks_uri_path: String,
    signature_enforced: bool,
}

#[derive(Debug, Deserialize)]
struct DiscoveryScope {
    name: String,
}

#[derive(Debug, Deserialize)]
struct OidcMetadata {
    issuer: String,
    authorization_endpoint: String,
    token_endpoint: String,
    jwks_uri: String,
}

#[derive(Debug, Deserialize)]
struct Jwks {
    keys: Vec<Jwk>,
}

#[derive(Debug, Deserialize)]
struct Jwk {
    kty: String,
    kid: Option<String>,
    alg: Option<String>,
    n: Option<String>,
    e: Option<String>,
}

#[derive(Debug, Deserialize)]
struct IdClaims {
    nonce: Option<String>,
}

fn clean_site_name(value: Option<String>) -> Option<String> {
    let text = value?.trim().to_string();
    if text.is_empty() || text.chars().count() > 80 {
        return None;
    }
    if text.contains(['<', '>']) || text.chars().any(char::is_control) {
        return None;
    }
    Some(text)
}

fn valid_client_id(value: &str) -> bool {
    (1..=128).contains(&value.len())
        && value
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | '~'))
}

fn valid_token(value: &str) -> bool {
    !value.is_empty() && value.len() <= 8192 && !value.chars().any(|ch| ch.is_whitespace())
}

fn check_path(path: &str) -> Result<(), CoreError> {
    if path.starts_with('/')
        && !path.starts_with("//")
        && !path.contains("://")
        && !path.contains('\\')
    {
        Ok(())
    } else {
        Err(CoreError::msg(
            "the server discovery document had an invalid path",
        ))
    }
}

pub(crate) fn intel_bridges_url(me: &Url) -> Url {
    let mut url = me.clone();
    url.set_path("/api/desktop/v1/intel/bridges");
    url.set_query(None);
    url.set_fragment(None);
    url
}

fn join(base: &Url, path: &str) -> Result<Url, CoreError> {
    check_path(path)?;
    let joined = base
        .join(path)
        .map_err(|_| CoreError::msg("the server discovery document had an invalid path"))?;
    if !same_origin(&joined, base) {
        return Err(CoreError::msg(
            "the server discovery document left its origin",
        ));
    }
    Ok(joined)
}

fn same_origin_url(base: &Url, value: &str) -> Result<Url, CoreError> {
    let url =
        Url::parse(value).map_err(|_| CoreError::msg("an OpenID endpoint was not a valid URL"))?;
    if !same_origin(&url, base) {
        return Err(CoreError::msg("an OpenID endpoint is not on this server"));
    }
    Ok(url)
}

fn string_field(value: &Value, name: &str) -> Result<String, CoreError> {
    value
        .get(name)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| CoreError::msg("the token response was incomplete"))
}

#[cfg(test)]
pub(crate) fn test_keypair() -> (rsa::RsaPrivateKey, String) {
    use rsa::pkcs8::{EncodePrivateKey, LineEnding};
    let mut rng = rand::thread_rng();
    let key = rsa::RsaPrivateKey::new(&mut rng, 2048).expect("rsa");
    let pem = key.to_pkcs8_pem(LineEnding::LF).expect("pem").to_string();
    (key, pem)
}

#[cfg(test)]
pub(crate) fn test_jwks(key: &rsa::RsaPrivateKey) -> Vec<u8> {
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use rsa::traits::PublicKeyParts;
    let n = URL_SAFE_NO_PAD.encode(key.n().to_bytes_be());
    let e = URL_SAFE_NO_PAD.encode(key.e().to_bytes_be());
    serde_json::to_vec(&serde_json::json!({
        "keys": [{ "kty": "RSA", "alg": "RS256", "kid": "example-key", "n": n, "e": e }]
    }))
    .unwrap()
}

#[cfg(test)]
pub(crate) fn test_sign(pem: &str, claims: &serde_json::Value) -> String {
    let mut header = jsonwebtoken::Header::new(Algorithm::RS256);
    header.kid = Some("example-key".to_string());
    jsonwebtoken::encode(
        &header,
        claims,
        &jsonwebtoken::EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap(),
    )
    .unwrap()
}

#[cfg(test)]
pub(crate) fn code_challenge_s256_for_test(verifier: &str) -> String {
    pkce::code_challenge_s256(verifier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use base64::engine::general_purpose::URL_SAFE_NO_PAD;
    use base64::Engine;
    use jsonwebtoken::{encode, EncodingKey, Header};
    use rsa::pkcs8::EncodePrivateKey;
    use rsa::traits::PublicKeyParts;
    use rsa::RsaPrivateKey;
    use serde_json::json;

    fn keypair() -> (RsaPrivateKey, String) {
        let mut rng = rand::thread_rng();
        let key = RsaPrivateKey::new(&mut rng, 2048).expect("rsa");
        let pem = key
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .expect("pem")
            .to_string();
        (key, pem)
    }

    fn jwks(key: &RsaPrivateKey, kid: &str) -> Vec<u8> {
        let n = URL_SAFE_NO_PAD.encode(key.n().to_bytes_be());
        let e = URL_SAFE_NO_PAD.encode(key.e().to_bytes_be());
        serde_json::to_vec(&json!({
            "keys": [{ "kty": "RSA", "alg": "RS256", "kid": kid, "n": n, "e": e }]
        }))
        .unwrap()
    }

    fn token(pem: &str, kid: &str, claims: serde_json::Value) -> String {
        let mut header = Header::new(Algorithm::RS256);
        header.kid = Some(kid.to_string());
        encode(
            &header,
            &claims,
            &EncodingKey::from_rsa_pem(pem.as_bytes()).unwrap(),
        )
        .unwrap()
    }

    #[test]
    fn accepts_a_matching_id_token() {
        let (key, pem) = keypair();
        let set = jwks(&key, "example-key");
        let now = chrono::Utc::now().timestamp();
        let jwt = token(
            &pem,
            "example-key",
            json!({
                "iss": "https://auth.example.com/o",
                "aud": "example-desktop-public-client",
                "sub": "1",
                "exp": now + 300,
                "iat": now,
                "nonce": "nonce-value"
            }),
        );
        validate_id_token(
            &jwt,
            &set,
            "https://auth.example.com/o",
            "example-desktop-public-client",
            Some("nonce-value"),
        )
        .unwrap();
    }

    #[test]
    fn rejects_bad_nonce_issuer_audience_and_algorithm() {
        let (key, pem) = keypair();
        let set = jwks(&key, "example-key");
        let now = chrono::Utc::now().timestamp();
        let claims = json!({
            "iss": "https://auth.example.com/o",
            "aud": "example-desktop-public-client",
            "sub": "1",
            "exp": now + 300,
            "iat": now,
            "nonce": "nonce-value"
        });
        let jwt = token(&pem, "example-key", claims.clone());
        assert!(validate_id_token(
            &jwt,
            &set,
            "https://auth.example.com/o",
            "example-desktop-public-client",
            Some("other-nonce"),
        )
        .is_err());
        assert!(validate_id_token(
            &jwt,
            &set,
            "https://evil.example/o",
            "example-desktop-public-client",
            Some("nonce-value"),
        )
        .is_err());
        assert!(validate_id_token(
            &jwt,
            &set,
            "https://auth.example.com/o",
            "other-client",
            Some("nonce-value"),
        )
        .is_err());

        let header = URL_SAFE_NO_PAD.encode(r#"{"alg":"none","kid":"example-key"}"#);
        let payload = URL_SAFE_NO_PAD.encode(claims.to_string());
        let unsigned = format!("{header}.{payload}.");
        assert!(validate_id_token(
            &unsigned,
            &set,
            "https://auth.example.com/o",
            "example-desktop-public-client",
            Some("nonce-value"),
        )
        .is_err());

        let expired = token(
            &pem,
            "example-key",
            json!({
                "iss": "https://auth.example.com/o",
                "aud": "example-desktop-public-client",
                "sub": "1",
                "exp": now - 3600,
                "iat": now - 3700,
                "nonce": "nonce-value"
            }),
        );
        assert!(validate_id_token(
            &expired,
            &set,
            "https://auth.example.com/o",
            "example-desktop-public-client",
            Some("nonce-value"),
        )
        .is_err());

        let wrong_kid = token(&pem, "other-key", claims);
        assert!(validate_id_token(
            &wrong_kid,
            &set,
            "https://auth.example.com/o",
            "example-desktop-public-client",
            Some("nonce-value"),
        )
        .is_err());
    }

    #[test]
    fn authorize_url_carries_s256_and_not_the_verifier() {
        let discovered = Discovered {
            client_id: "example-desktop-public-client".to_string(),
            site_name: None,
            scopes: HashSet::new(),
            authorize: Url::parse("https://auth.example.com/o/authorize/").unwrap(),
            token: Url::parse("https://auth.example.com/o/token/").unwrap(),
            jwks: Url::parse("https://auth.example.com/o/.well-known/jwks.json").unwrap(),
            issuer: "https://auth.example.com/o".to_string(),
            me: Url::parse("https://auth.example.com/api/desktop/v1/me").unwrap(),
            modules: Url::parse("https://auth.example.com/api/desktop/v1/modules").unwrap(),
            revoke: Url::parse("https://auth.example.com/o/revoke_token/").unwrap(),
        };
        let pending = start_login(
            &discovered,
            "http://127.0.0.1:9/callback",
            &login_scope(&discovered, &[]),
        );
        let text = pending.authorize_url.as_str();
        assert!(text.contains("code_challenge_method=S256"));
        assert!(text.contains("example-desktop-public-client"));
        assert!(text.contains("redirect_uri="));
        assert!(!text.contains(&pending.verifier));
        assert!(text.contains("prompt=select_account"));
        let challenge = pkce::code_challenge_s256(&pending.verifier);
        assert!(text.contains(&challenge));
    }

    #[test]
    fn login_scope_adds_only_listed_module_scopes() {
        let mut discovered = Discovered {
            client_id: "example-desktop-public-client".to_string(),
            site_name: None,
            scopes: HashSet::from([
                "desktop.core".to_string(),
                "desktop.pilotstats.upload".to_string(),
                "desktop.example.read".to_string(),
            ]),
            authorize: Url::parse("https://auth.example.com/o/authorize/").unwrap(),
            token: Url::parse("https://auth.example.com/o/token/").unwrap(),
            jwks: Url::parse("https://auth.example.com/o/.well-known/jwks.json").unwrap(),
            issuer: "https://auth.example.com/o".to_string(),
            me: Url::parse("https://auth.example.com/api/desktop/v1/me").unwrap(),
            modules: Url::parse("https://auth.example.com/api/desktop/v1/modules").unwrap(),
            revoke: Url::parse("https://auth.example.com/o/revoke_token/").unwrap(),
        };
        let enabled = vec![
            "desktop.pilotstats.upload".to_string(),
            "desktop.removed.read".to_string(),
            "desktop.example.read".to_string(),
        ];
        assert_eq!(
            login_scope(&discovered, &enabled),
            "openid profile offline_access desktop.core desktop.example.read desktop.pilotstats.upload"
        );
        assert_eq!(login_scope(&discovered, &[]), LOGIN_SCOPE);
        discovered.scopes.insert("openid email".to_string());
        // Only module-shaped names are ever added, whatever the server lists.
        assert_eq!(
            login_scope(&discovered, &["openid email".to_string()]),
            LOGIN_SCOPE
        );
        let pending = start_login(
            &discovered,
            "http://127.0.0.1:9/callback",
            &login_scope(&discovered, &enabled),
        );
        let scope: String = pending
            .authorize_url
            .query_pairs()
            .find(|(key, _)| key == "scope")
            .map(|(_, value)| value.into_owned())
            .unwrap();
        assert!(scope.ends_with("desktop.pilotstats.upload"));
        assert!(!scope.contains("removed"));
    }
}
