//! End-to-end sign-in against a local mock of the bridge and the OIDC provider.

use crate::keychain::{KeychainError, RefreshTokenStore};
use crate::oidc::code_challenge_s256_for_test;
use crate::App;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

struct MemoryStore {
    items: Mutex<HashMap<String, String>>,
    fail: Mutex<bool>,
    deletes: AtomicUsize,
}

impl MemoryStore {
    fn new() -> Self {
        Self {
            items: Mutex::new(HashMap::new()),
            fail: Mutex::new(false),
            deletes: AtomicUsize::new(0),
        }
    }
}

impl RefreshTokenStore for MemoryStore {
    fn get(&self, profile_id: &str) -> Result<Option<String>, KeychainError> {
        Ok(self.items.lock().expect("lock").get(profile_id).cloned())
    }

    fn set(&self, profile_id: &str, token: &str) -> Result<(), KeychainError> {
        if *self.fail.lock().expect("lock") {
            return Err(KeychainError::Unavailable);
        }
        self.items
            .lock()
            .expect("lock")
            .insert(profile_id.to_string(), token.to_string());
        Ok(())
    }

    fn delete(&self, profile_id: &str) -> Result<(), KeychainError> {
        self.deletes.fetch_add(1, Ordering::SeqCst);
        self.items.lock().expect("lock").remove(profile_id);
        Ok(())
    }
}

struct Mock {
    origin: String,
    pem: String,
    jwks: Vec<u8>,
    nonce: Mutex<Option<String>>,
    challenge: Mutex<Option<String>>,
    seen_verifier: Mutex<Option<String>>,
    token_posts: AtomicUsize,
    enforce_signature: bool,
}

fn spawn_mock(enforce_signature: bool) -> Arc<Mock> {
    let (key, pem) = crate::oidc::test_keypair();
    let jwks = crate::oidc::test_jwks(&key);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let mock = Arc::new(Mock {
        origin: format!("http://127.0.0.1:{port}"),
        pem,
        jwks,
        nonce: Mutex::new(None),
        challenge: Mutex::new(None),
        seen_verifier: Mutex::new(None),
        token_posts: AtomicUsize::new(0),
        enforce_signature,
    });
    let serve = Arc::clone(&mock);
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let Ok(request) = read_http(&mut stream) else {
                continue;
            };
            let response = route(&serve, &request);
            let _ = stream.write_all(&response);
        }
    });
    mock
}

struct HttpRequest {
    method: String,
    path: String,
    headers: String,
    body: String,
}

fn read_http(stream: &mut std::net::TcpStream) -> std::io::Result<HttpRequest> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let count = stream.read(&mut tmp)?;
        if count == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..count]);
        if buf.windows(4).any(|window| window == b"\r\n\r\n") {
            break;
        }
        if buf.len() > 64 * 1024 {
            return Err(std::io::Error::other("too large"));
        }
    }
    let header_end = buf
        .windows(4)
        .position(|window| window == b"\r\n\r\n")
        .unwrap_or(buf.len());
    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
    let mut body = buf[header_end + 4..].to_vec();
    let length = head
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            if name.eq_ignore_ascii_case("content-length") {
                value.trim().parse::<usize>().ok()
            } else {
                None
            }
        })
        .unwrap_or(0);
    while body.len() < length {
        let count = stream.read(&mut tmp)?;
        if count == 0 {
            break;
        }
        body.extend_from_slice(&tmp[..count]);
    }
    let mut lines = head.split("\r\n");
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split(' ');
    let method = parts.next().unwrap_or("").to_string();
    let target = parts.next().unwrap_or("").to_string();
    let path = target.split('?').next().unwrap_or("").to_string();
    Ok(HttpRequest {
        method,
        path,
        headers: head,
        body: String::from_utf8_lossy(&body[..body.len().min(length.max(body.len()))]).to_string(),
    })
}

fn route(mock: &Mock, request: &HttpRequest) -> Vec<u8> {
    let json = |value: serde_json::Value| respond(200, &value.to_string());
    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/api/desktop/v1/discovery") => json(serde_json::json!({
            "api": "aa-desktop-bridge",
            "api_version": 1,
            "api_versions": [1],
            "client_id": "example-desktop-public-client",
            "issuer_path": "/o",
            "authorization_endpoint_path": "/o/authorize/",
            "token_endpoint_path": "/o/token/",
            "jwks_uri_path": "/o/.well-known/jwks.json",
            "scopes": [{"name": "desktop.core", "description": "core"}],
            "services": {},
            "signature": null,
            "signature_scheme": "ed25519",
            "signature_enforced": mock.enforce_signature
        })),
        ("GET", "/o/.well-known/openid-configuration") => json(serde_json::json!({
            "issuer": format!("{}/o", mock.origin),
            "authorization_endpoint": format!("{}/o/authorize/", mock.origin),
            "token_endpoint": format!("{}/o/token/", mock.origin),
            "jwks_uri": format!("{}/o/.well-known/jwks.json", mock.origin)
        })),
        ("GET", "/o/.well-known/jwks.json") => respond(200, &String::from_utf8_lossy(&mock.jwks)),
        ("POST", "/o/token/") => token(mock, &request.body),
        ("GET", "/api/desktop/v1/me") => {
            if !request.headers.contains("Bearer example-access-token") {
                return respond(401, "{\"detail\":\"unauthorized\"}");
            }
            json(serde_json::json!({
                "user_id": 1,
                "username": "pilot",
                "main_character": {"character_id": 100, "character_name": "Pilot One", "corporation_name": null, "alliance_name": null},
                "state": "Member",
                "groups": ["Members"],
                "permissions": [],
                "scopes": ["desktop.core"],
                "modules_available": []
            }))
        }
        ("GET", "/api/desktop/v1/modules") => {
            if !request.headers.contains("Bearer example-access-token") {
                return respond(401, "{\"detail\":\"unauthorized\"}");
            }
            json(serde_json::json!({
                "links": [{
                    "id": "timers:list",
                    "kind": "link",
                    "label": "Timers",
                    "url_name": "timers:list",
                    "path": "/timers/",
                    "order": 10,
                    "count": null
                }],
                "packages": []
            }))
        }
        _ => respond(404, "not found"),
    }
}

fn token(mock: &Mock, body: &str) -> Vec<u8> {
    mock.token_posts.fetch_add(1, Ordering::SeqCst);
    let pairs: HashMap<String, String> = url::form_urlencoded::parse(body.as_bytes())
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect();
    if pairs.get("client_id").map(String::as_str) != Some("example-desktop-public-client") {
        return respond(400, "{\"error\":\"invalid_client\"}");
    }
    if pairs.get("grant_type").map(String::as_str) == Some("refresh_token") {
        if pairs.get("refresh_token").map(String::as_str) != Some("example-refresh-token") {
            return respond(400, "{\"error\":\"invalid_grant\"}");
        }
        return respond(200, &token_json(mock, "example-refresh-token-2", false));
    }
    let verifier = pairs.get("code_verifier").cloned().unwrap_or_default();
    *mock.seen_verifier.lock().expect("lock") = Some(verifier);
    respond(200, &token_json(mock, "example-refresh-token", true))
}

fn token_json(mock: &Mock, refresh: &str, with_nonce: bool) -> String {
    let now = chrono::Utc::now().timestamp();
    let mut claims = serde_json::json!({
        "iss": format!("{}/o", mock.origin),
        "aud": "example-desktop-public-client",
        "sub": "1",
        "exp": now + 300,
        "iat": now
    });
    if with_nonce {
        if let Some(nonce) = mock.nonce.lock().expect("lock").clone() {
            claims["nonce"] = serde_json::Value::String(nonce);
        }
    }
    let jwt = crate::oidc::test_sign(&mock.pem, &claims);
    serde_json::json!({
        "access_token": "example-access-token",
        "token_type": "Bearer",
        "expires_in": 60,
        "refresh_token": refresh,
        "id_token": jwt
    })
    .to_string()
}

fn respond(status: u16, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )
    .into_bytes()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn login_stores_the_refresh_token_in_the_keychain_only() {
    let mock = spawn_mock(false);
    let dir = std::env::temp_dir().join(format!("aa-desktop-flow-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(MemoryStore::new());
    let app = App::with_store(&dir, store.clone(), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();

    let origin = mock.origin.clone();
    let nonce_slot = Arc::clone(&mock);
    app.sign_in(move |url| {
        assert!(url.as_str().starts_with(&format!("{origin}/o/authorize/")));
        assert!(!url.as_str().contains("code_verifier"));
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        *nonce_slot.nonce.lock().expect("lock") = pairs.get("nonce").cloned();
        *nonce_slot.challenge.lock().expect("lock") = pairs.get("code_challenge").cloned();
        let redirect = pairs.get("redirect_uri").expect("redirect").clone();
        let state = pairs.get("state").expect("state").clone();
        let target = format!("{redirect}?code=from-the-browser&state={state}");
        std::net::TcpStream::connect(
            target
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap(),
        )
        .and_then(|mut stream| {
            let host = target
                .trim_start_matches("http://")
                .split('/')
                .next()
                .unwrap();
            let path = target.split(host).nth(1).unwrap();
            write!(
                stream,
                "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
            )?;
            let mut page = String::new();
            stream.read_to_string(&mut page)?;
            assert!(!page.contains("from-the-browser"));
            assert!(!page.contains(&state));
            Ok(())
        })
        .map_err(|error| crate::CoreError::msg(error.to_string()))
    })
    .await
    .unwrap();

    let saved = store
        .get(&app.list_servers()[0].id.to_string())
        .unwrap()
        .unwrap();
    assert_eq!(saved, "example-refresh-token");
    let verifier = mock.seen_verifier.lock().expect("lock").clone().unwrap();
    let challenge = mock.challenge.lock().expect("lock").clone().unwrap();
    assert_eq!(code_challenge_s256_for_test(&verifier), challenge);

    let session = app.session().await.unwrap();
    assert!(session.signed_in);
    assert_eq!(session.persistence, "keychain");
    assert_eq!(session.username.as_deref(), Some("pilot"));
    assert_eq!(session.main_character.as_deref(), Some("Pilot One"));

    let links = app.launcher().await.unwrap();
    assert_eq!(links.len(), 1);
    let target = app.link_target(&links[0].id).unwrap();
    assert_eq!(target.as_str(), format!("{}/timers/", mock.origin));

    let diagnostics = app.diagnostics();
    assert!(!diagnostics.contains("example-refresh-token"));
    assert!(!diagnostics.contains("example-access-token"));
    let raw = std::fs::read_to_string(dir.join("servers.json")).unwrap();
    assert!(!raw.contains("example-refresh-token"));
    assert!(!raw.contains("example-access-token"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn keychain_failure_keeps_the_session_in_memory() {
    let mock = spawn_mock(false);
    let dir = std::env::temp_dir().join(format!("aa-desktop-mem-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(MemoryStore::new());
    *store.fail.lock().expect("lock") = true;
    let app = App::with_store(&dir, store.clone(), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();
    let nonce_slot = Arc::clone(&mock);
    app.sign_in(move |url| {
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        *nonce_slot.nonce.lock().expect("lock") = pairs.get("nonce").cloned();
        let redirect = pairs.get("redirect_uri").unwrap().clone();
        let state = pairs.get("state").unwrap().clone();
        hit(&redirect, &state)
    })
    .await
    .unwrap();
    let session = app.session().await.unwrap();
    assert_eq!(session.persistence, "session-only");
    assert!(session.warning.unwrap().contains("keychain"));
    assert!(store.items.lock().expect("lock").is_empty());
    assert_eq!(store.delete_count_for_test(), 0);
    let _ = std::fs::remove_dir_all(&dir);
}

impl MemoryStore {
    fn delete_count_for_test(&self) -> usize {
        self.deletes.load(Ordering::SeqCst)
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enforced_discovery_signature_is_refused() {
    let mock = spawn_mock(true);
    let dir = std::env::temp_dir().join(format!("aa-desktop-sig-{}", uuid::Uuid::new_v4()));
    let app = App::with_store(&dir, Arc::new(MemoryStore::new()), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    let error = app.add_server("Example", &mock.origin).await.unwrap_err();
    assert!(error.to_string().contains("publisher-key"));
    assert!(app.list_servers().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn release_ui_cannot_turn_on_development_http() {
    let dir = std::env::temp_dir().join(format!("aa-desktop-release-{}", uuid::Uuid::new_v4()));
    let app = App::with_store(&dir, Arc::new(MemoryStore::new()), false).unwrap();
    assert!(app.set_allow_http_localhost(true).is_err());
    assert!(!app.runtime_config().allow_http_localhost);
    std::fs::write(dir.join("config.json"), r#"{"allowHttpLocalhost": true}"#).unwrap();
    let app = App::with_store(&dir, Arc::new(MemoryStore::new()), false).unwrap();
    assert!(app.runtime_config().allow_http_localhost);
    app.set_allow_http_localhost(false).unwrap();
    assert!(!app.runtime_config().allow_http_localhost);
    let _ = std::fs::remove_dir_all(&dir);
}

fn hit(redirect: &str, state: &str) -> Result<(), crate::CoreError> {
    let host = redirect
        .trim_start_matches("http://")
        .split('/')
        .next()
        .unwrap();
    let mut stream = std::net::TcpStream::connect(host)
        .map_err(|error| crate::CoreError::msg(error.to_string()))?;
    let path = format!("/callback?code=from-the-browser&state={state}");
    write!(
        stream,
        "GET {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .map_err(|error| crate::CoreError::msg(error.to_string()))?;
    let mut page = String::new();
    stream
        .read_to_string(&mut page)
        .map_err(|error| crate::CoreError::msg(error.to_string()))?;
    if page.contains("from-the-browser") || page.contains(state) {
        return Err(crate::CoreError::msg("callback page reflected the query"));
    }
    Ok(())
}
