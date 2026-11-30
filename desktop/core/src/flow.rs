//! End-to-end sign-in against a local mock of the bridge and the OIDC provider.

use crate::keychain::{KeychainError, RefreshTokenStore};
use crate::oidc::code_challenge_s256_for_test;
use crate::App;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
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
    /// The last sign-in asked for the module scope and the mock granted it.
    consented: AtomicBool,
    /// Never grant the module scope, even when asked.
    never_grant: AtomicBool,
    /// Answer the next module call with 401 (an access token revoked early).
    reject_module_once: AtomicBool,
    module_calls: AtomicUsize,
    last_upload: Mutex<Option<String>>,
    /// File names of every upload, in order.
    uploads: Mutex<Vec<String>>,
    /// Answer uploads with 429 and Retry-After: 30.
    throttle_uploads: AtomicBool,
    /// Serve the OpenID configuration only at the trailing-slash path and
    /// redirect the spec path to it, as Alliance Auth's provider does.
    slash_metadata: AtomicBool,
    /// The next N refresh grants fail with a server error. The saved token
    /// must stay put.
    fail_refresh: AtomicUsize,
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
        consented: AtomicBool::new(false),
        never_grant: AtomicBool::new(false),
        reject_module_once: AtomicBool::new(false),
        module_calls: AtomicUsize::new(0),
        last_upload: Mutex::new(None),
        uploads: Mutex::new(Vec::new()),
        throttle_uploads: AtomicBool::new(false),
        slash_metadata: AtomicBool::new(false),
        fail_refresh: AtomicUsize::new(0),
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
            "scopes": [
                {"name": "desktop.core", "description": "core"},
                {"name": "desktop.pilotstats.upload", "description": "upload"}
            ],
            "services": {},
            "signature": null,
            "signature_scheme": "ed25519",
            "signature_enforced": mock.enforce_signature
        })),
        ("GET", "/o/.well-known/openid-configuration")
            if mock.slash_metadata.load(Ordering::SeqCst) =>
        {
            format!(
                "HTTP/1.1 301 Moved Permanently\r\nLocation: {}/o/.well-known/openid-configuration/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                mock.origin
            )
            .into_bytes()
        }
        ("GET", "/o/.well-known/openid-configuration" | "/o/.well-known/openid-configuration/") => json(serde_json::json!({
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
                "scopes": if request.headers.contains(PS_TOKEN) {
                    serde_json::json!(["desktop.core", "desktop.pilotstats.upload"])
                } else {
                    serde_json::json!(["desktop.core"])
                },
                "modules_available": ["pilotstats"],
                "characters": [{
                    "character_id": 100,
                    "character_name": "Pilot One",
                    "corporation_id": 200,
                    "corporation_name": "Example Corp",
                    "corporation_ticker": "EXC",
                    "alliance_id": null,
                    "alliance_name": null,
                    "alliance_ticker": null,
                    "is_main": true
                }]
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
                "modules": [{
                    "id": "pilotstats",
                    "name": "Pilot Stats",
                    "version": "0.2.0",
                    "path": "modules/pilotstats/",
                    "scopes": [{
                        "name": "desktop.pilotstats.upload",
                        "description": "Upload your combat logs.",
                        "granted": request.headers.contains(PS_TOKEN)
                    }]
                }],
                "packages": []
            }))
        }
        (_, path) if path.starts_with("/api/desktop/v1/modules/pilotstats/") => {
            module_route(mock, request)
        }
        _ => respond(404, "not found"),
    }
}

const PS_TOKEN: &str = "Bearer example-access-token-ps";

fn module_route(mock: &Mock, request: &HttpRequest) -> Vec<u8> {
    mock.module_calls.fetch_add(1, Ordering::SeqCst);
    if mock.reject_module_once.swap(false, Ordering::SeqCst) {
        return respond(401, r#"{"detail":"Unauthorized"}"#);
    }
    if !request.headers.contains("Bearer example-access-token") {
        return respond(401, r#"{"detail":"Unauthorized"}"#);
    }
    if !request.headers.contains(PS_TOKEN) {
        return respond(403, r#"{"detail":"insufficient_scope"}"#);
    }
    let leaf = request
        .path
        .trim_start_matches("/api/desktop/v1/modules/pilotstats/");
    match (request.method.as_str(), leaf) {
        ("GET", "characters") => respond(200, r#"{"characters":["Pilot One"]}"#),
        ("POST", "upload") => {
            if mock.throttle_uploads.load(Ordering::SeqCst) {
                return respond_with(429, r#"{"result":"throttled"}"#, "Retry-After: 30\r\n");
            }
            *mock.last_upload.lock().expect("lock") = Some(request.body.clone());
            let name = request
                .body
                .split("filename=\"")
                .nth(1)
                .and_then(|rest| rest.split('"').next())
                .unwrap_or("")
                .to_string();
            let mut uploads = mock.uploads.lock().expect("lock");
            let seen = uploads.contains(&name);
            uploads.push(name);
            if seen {
                respond(
                    200,
                    r#"{"result":"updated","new_lines":1,"session_id":1,"session_url":"/pilotstats/session/1/","character":"Pilot One"}"#,
                )
            } else {
                respond(
                    200,
                    r#"{"result":"created","new_lines":3,"session_id":1,"session_url":"/pilotstats/session/1/","character":"Pilot One"}"#,
                )
            }
        }
        ("GET", "denied") => respond(403, r#"{"detail":"permission_denied"}"#),
        ("GET", "slow") => respond_with(429, r#"{"result":"throttled"}"#, "Retry-After: 7\r\n"),
        ("GET", "html") => {
            b"HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 4\r\nConnection: close\r\n\r\n<p/>"
                .to_vec()
        }
        _ => respond(404, r#"{"detail":"Not Found"}"#),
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
        let left = mock.fail_refresh.load(Ordering::SeqCst);
        if left > 0 {
            mock.fail_refresh.fetch_sub(1, Ordering::SeqCst);
            return respond(503, r#"{"error":"temporarily_unavailable"}"#);
        }
        if pairs.get("refresh_token").map(String::as_str) != Some("example-refresh-token") {
            return respond(400, "{\"error\":\"invalid_grant\"}");
        }
        return respond(200, &token_json(mock, "example-refresh-token-2", false));
    }
    if pairs.get("code").map(String::as_str) != Some("from-the-browser") {
        return respond(400, r#"{"error":"invalid_grant"}"#);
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
    let access = if mock.consented.load(Ordering::SeqCst) {
        "example-access-token-ps"
    } else {
        "example-access-token"
    };
    serde_json::json!({
        "access_token": access,
        "token_type": "Bearer",
        "expires_in": 60,
        "refresh_token": refresh,
        "id_token": jwt
    })
    .to_string()
}

fn respond(status: u16, body: &str) -> Vec<u8> {
    respond_with(status, body, "")
}

fn respond_with(status: u16, body: &str, extra_headers: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status} OK\r\nContent-Type: application/json\r\n{extra_headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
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
    assert_eq!(session.characters.len(), 1);
    assert!(session.characters[0].is_main);
    assert_eq!(
        session.characters[0].corporation_name.as_deref(),
        Some("Example Corp")
    );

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

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_restart_reloads_the_refresh_token_and_refreshes_silently() {
    let mock = spawn_mock(false);
    let dir = std::env::temp_dir().join(format!("aa-desktop-restart-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(MemoryStore::new());
    let app = App::with_store(&dir, store.clone(), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();
    sign_in_example(&app, &mock).await;
    assert_eq!(
        store
            .get(&app.list_servers()[0].id.to_string())
            .unwrap()
            .as_deref(),
        Some("example-refresh-token")
    );

    // A new process: same profiles, same keychain, empty memory.
    let restarted = App::with_store(&dir, store.clone(), true).unwrap();
    restarted.resume_saved().await;
    let session = restarted.session().await.unwrap();
    assert!(session.signed_in);
    assert_eq!(session.persistence, "keychain");
    assert_eq!(session.username.as_deref(), Some("pilot"));
    assert_eq!(
        store
            .get(&restarted.list_servers()[0].id.to_string())
            .unwrap()
            .as_deref(),
        Some("example-refresh-token-2")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_refresh_outage_keeps_the_saved_token_for_the_next_launch() {
    let mock = spawn_mock(false);
    let dir = std::env::temp_dir().join(format!("aa-desktop-outage-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(MemoryStore::new());
    let app = App::with_store(&dir, store.clone(), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();
    sign_in_example(&app, &mock).await;
    let id = app.list_servers()[0].id.to_string();

    // More failures than the startup retries. The token must still be there.
    mock.fail_refresh.store(5, Ordering::SeqCst);
    let restarted = App::with_store(&dir, store.clone(), true).unwrap();
    let session = restarted.session().await.unwrap();
    assert!(!session.signed_in);
    assert!(session.warning.is_some());
    assert_eq!(
        store.get(&id).unwrap().as_deref(),
        Some("example-refresh-token")
    );

    mock.fail_refresh.store(0, Ordering::SeqCst);
    let session = restarted.session().await.unwrap();
    assert!(session.signed_in);
    assert_eq!(session.username.as_deref(), Some("pilot"));
    assert_eq!(session.main_character.as_deref(), Some("Pilot One"));
    assert!(!restarted.launcher().await.unwrap().is_empty());
    assert_eq!(
        store.get(&id).unwrap().as_deref(),
        Some("example-refresh-token-2")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_that_appears_after_a_miss_still_restores_server_info() {
    let mock = spawn_mock(false);
    let dir = std::env::temp_dir().join(format!("aa-desktop-late-token-{}", uuid::Uuid::new_v4()));
    let store = Arc::new(MemoryStore::new());
    let app = App::with_store(&dir, store.clone(), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();
    sign_in_example(&app, &mock).await;
    let id = app.list_servers()[0].id.to_string();
    let saved = store.get(&id).unwrap().unwrap();

    // Same as a launch that looked before the credential was readable.
    store.delete(&id).unwrap();
    let restarted = App::with_store(&dir, store.clone(), true).unwrap();
    let missed = restarted.session().await.unwrap();
    assert!(!missed.signed_in);

    store.set(&id, &saved).unwrap();
    let session = restarted.session().await.unwrap();
    assert!(session.signed_in, "a later keychain read must sign back in");
    assert_eq!(session.username.as_deref(), Some("pilot"));
    assert_eq!(session.main_character.as_deref(), Some("Pilot One"));
    assert_eq!(session.groups, vec!["Members".to_string()]);
    assert!(!restarted.launcher().await.unwrap().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

async fn sign_in_example(app: &App, mock: &Arc<Mock>) {
    let nonce_slot = Arc::clone(mock);
    app.sign_in(move |url| {
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        *nonce_slot.nonce.lock().expect("lock") = pairs.get("nonce").cloned();
        let redirect = pairs.get("redirect_uri").expect("redirect").clone();
        let state = pairs.get("state").expect("state").clone();
        hit(&redirect, &state)
    })
    .await
    .unwrap();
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

// --- module scopes, consent, and module calls --------------------------------

use crate::{ModuleBody, ModuleError, ModuleMethod};

/// A browser that follows the authorize URL and comes back with a code. It
/// records the requested scope and "consents" to the module scope unless the
/// mock refuses it.
fn consenting_browser(
    mock: &Arc<Mock>,
    seen_scope: Arc<Mutex<Option<String>>>,
) -> impl FnOnce(&url::Url) -> Result<(), crate::CoreError> {
    let mock = Arc::clone(mock);
    move |url| {
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        *mock.nonce.lock().expect("lock") = pairs.get("nonce").cloned();
        let scope = pairs.get("scope").cloned().unwrap_or_default();
        let asked = scope
            .split(' ')
            .any(|name| name == "desktop.pilotstats.upload");
        mock.consented.store(
            asked && !mock.never_grant.load(Ordering::SeqCst),
            Ordering::SeqCst,
        );
        *seen_scope.lock().expect("lock") = Some(scope);
        hit(&pairs["redirect_uri"], &pairs["state"])
    }
}

/// A browser where the user presses "Deny" on the consent page.
fn denying_browser(mock: &Arc<Mock>) -> impl FnOnce(&url::Url) -> Result<(), crate::CoreError> {
    let _ = mock;
    move |url| {
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        let redirect = &pairs["redirect_uri"];
        let host = redirect
            .trim_start_matches("http://")
            .split('/')
            .next()
            .unwrap();
        let mut stream = std::net::TcpStream::connect(host)
            .map_err(|error| crate::CoreError::msg(error.to_string()))?;
        write!(
            stream,
            "GET /callback?error=access_denied&state={} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n",
            pairs["state"]
        )
        .map_err(|error| crate::CoreError::msg(error.to_string()))?;
        let mut page = String::new();
        let _ = stream.read_to_string(&mut page);
        Ok(())
    }
}

async fn signed_in(mock: &Arc<Mock>) -> (App, std::path::PathBuf, uuid::Uuid) {
    let dir = std::env::temp_dir().join(format!("aa-desktop-modules-{}", uuid::Uuid::new_v4()));
    let app = App::with_store(&dir, Arc::new(MemoryStore::new()), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    app.add_server("Example", &mock.origin).await.unwrap();
    let scope = Arc::new(Mutex::new(None));
    app.sign_in(consenting_browser(mock, Arc::clone(&scope)))
        .await
        .unwrap();
    let asked = scope.lock().expect("lock").clone().unwrap();
    assert_eq!(asked, "openid profile offline_access desktop.core");
    let id = app.list_servers()[0].id;
    (app, dir, id)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn enabling_a_module_asks_for_its_scope_and_then_calls_work() {
    let mock = spawn_mock(false);
    let (app, dir, id) = signed_in(&mock).await;

    let modules = app.modules().await.unwrap();
    assert_eq!(modules.len(), 1);
    assert_eq!(modules[0].id, "pilotstats");
    assert!(!modules[0].enabled);
    assert!(!modules[0].fully_granted());

    // Not turned on yet: the core does not even send the request.
    let before = mock.module_calls.load(Ordering::SeqCst);
    let error = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Get,
            "characters",
            &[],
            &ModuleBody::None,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, ModuleError::NotEnabled));
    assert_eq!(mock.module_calls.load(Ordering::SeqCst), before);

    let scope = Arc::new(Mutex::new(None));
    let modules = app
        .enable_module("pilotstats", consenting_browser(&mock, Arc::clone(&scope)))
        .await
        .unwrap();
    let asked = scope.lock().expect("lock").clone().unwrap();
    assert_eq!(
        asked,
        "openid profile offline_access desktop.core desktop.pilotstats.upload"
    );
    assert!(modules[0].enabled);
    assert!(modules[0].fully_granted());
    let session = app.session().await.unwrap();
    assert!(session
        .scopes
        .contains(&"desktop.pilotstats.upload".to_string()));

    let response = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Get,
            "characters",
            &[],
            &ModuleBody::None,
        )
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(response.body["characters"][0], "Pilot One");

    let upload = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Post,
            "upload",
            &[],
            &ModuleBody::File {
                field: "log_file".to_string(),
                file_name: "20260914_222751.txt".to_string(),
                bytes: b"  Listener: Pilot One\n".to_vec(),
            },
        )
        .await
        .unwrap();
    assert_eq!(upload.body["result"], "created");
    let sent = mock.last_upload.lock().expect("lock").clone().unwrap();
    assert!(sent.contains("name=\"log_file\""));
    assert!(sent.contains("filename=\"20260914_222751.txt\""));
    assert!(sent.contains("Listener: Pilot One"));

    // The scope name is saved with the profile; no token is.
    let raw = std::fs::read_to_string(dir.join("servers.json")).unwrap();
    assert!(raw.contains("desktop.pilotstats.upload"));
    assert!(!raw.contains("example-access-token"));
    assert!(!raw.contains("example-refresh-token"));

    // Turning it off stops calls at once, before any network request.
    let modules = app.disable_module("pilotstats").await.unwrap();
    assert!(!modules[0].enabled);
    let before = mock.module_calls.load(Ordering::SeqCst);
    let error = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Get,
            "characters",
            &[],
            &ModuleBody::None,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, ModuleError::NotEnabled));
    assert_eq!(mock.module_calls.load(Ordering::SeqCst), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn denying_consent_leaves_the_module_off() {
    let mock = spawn_mock(false);
    let (app, dir, id) = signed_in(&mock).await;
    let error = app
        .enable_module("pilotstats", denying_browser(&mock))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("cancelled"));
    assert!(app.list_servers()[0].id == id);
    let raw = std::fs::read_to_string(dir.join("servers.json")).unwrap();
    assert!(!raw.contains("desktop.pilotstats.upload"));
    // The old sign-in still works.
    assert!(app.session().await.unwrap().signed_in);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_scope_the_server_does_not_grant_leaves_the_module_off() {
    let mock = spawn_mock(false);
    mock.never_grant.store(true, Ordering::SeqCst);
    let (app, dir, _id) = signed_in(&mock).await;
    let scope = Arc::new(Mutex::new(None));
    let error = app
        .enable_module("pilotstats", consenting_browser(&mock, scope))
        .await
        .unwrap_err();
    assert!(error.to_string().contains("did not grant"));
    let raw = std::fs::read_to_string(dir.join("servers.json")).unwrap();
    assert!(!raw.contains("desktop.pilotstats.upload"));
    assert!(!app.modules().await.unwrap()[0].enabled);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn module_calls_refresh_once_on_401_and_map_errors() {
    let mock = spawn_mock(false);
    let (app, dir, id) = signed_in(&mock).await;
    let scope = Arc::new(Mutex::new(None));
    app.enable_module("pilotstats", consenting_browser(&mock, scope))
        .await
        .unwrap();

    // 401 once: one refresh, one retry, then success.
    let posts = mock.token_posts.load(Ordering::SeqCst);
    mock.reject_module_once.store(true, Ordering::SeqCst);
    let response = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Get,
            "characters",
            &[],
            &ModuleBody::None,
        )
        .await
        .unwrap();
    assert_eq!(response.status, 200);
    assert_eq!(mock.token_posts.load(Ordering::SeqCst), posts + 1);

    let get = |path: &'static str| {
        let app = &app;
        async move {
            app.module_request(
                id,
                "pilotstats",
                ModuleMethod::Get,
                path,
                &[],
                &ModuleBody::None,
            )
            .await
        }
    };
    assert!(matches!(get("denied").await, Err(ModuleError::Forbidden)));
    assert!(matches!(
        get("slow").await,
        Err(ModuleError::Throttled { retry_after: 7 })
    ));
    assert!(matches!(get("html").await, Err(ModuleError::Other(_))));
    let missing = get("missing").await.unwrap();
    assert_eq!(missing.status, 404);

    // Paths that leave the namespace are refused before anything is sent.
    let before = mock.module_calls.load(Ordering::SeqCst);
    for bad in [
        "../me",
        "../../discovery",
        "characters?x=1",
        "%2e%2e/me",
        "/me",
    ] {
        let error = app
            .module_request(
                id,
                "pilotstats",
                ModuleMethod::Get,
                bad,
                &[],
                &ModuleBody::None,
            )
            .await
            .unwrap_err();
        assert!(matches!(error, ModuleError::Other(_)), "{bad}");
    }
    let error = app
        .module_request(id, "core", ModuleMethod::Get, "x", &[], &ModuleBody::None)
        .await
        .unwrap_err();
    assert!(matches!(error, ModuleError::NotEnabled));
    assert_eq!(mock.module_calls.load(Ordering::SeqCst), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_token_missing_the_scope_asks_for_consent_again() {
    let mock = spawn_mock(false);
    let (app, dir, id) = signed_in(&mock).await;
    let scope = Arc::new(Mutex::new(None));
    app.enable_module("pilotstats", consenting_browser(&mock, scope))
        .await
        .unwrap();
    // The server-side grant changes (e.g. the admin re-registered the app)
    // and the next sign-in comes back without the module scope.
    mock.consented.store(false, Ordering::SeqCst);
    app.sign_out().await.unwrap();
    app.sign_in(denying_or_plain(&mock)).await.unwrap();
    let error = app
        .module_request(
            id,
            "pilotstats",
            ModuleMethod::Get,
            "characters",
            &[],
            &ModuleBody::None,
        )
        .await
        .unwrap_err();
    assert!(matches!(error, ModuleError::NeedsConsent));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Signs in without granting the module scope, whatever was asked.
fn denying_or_plain(mock: &Arc<Mock>) -> impl FnOnce(&url::Url) -> Result<(), crate::CoreError> {
    let mock = Arc::clone(mock);
    move |url| {
        mock.never_grant.store(true, Ordering::SeqCst);
        let pairs: HashMap<String, String> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        *mock.nonce.lock().expect("lock") = pairs.get("nonce").cloned();
        mock.consented.store(false, Ordering::SeqCst);
        hit(&pairs["redirect_uri"], &pairs["state"])
    }
}

// --- Gamelog watcher -----------------------------------------------------------

use crate::{GamelogWatcher, WatchState};

const OWN_LOG: &str = "------------------------------------------------------------\r\n  Gamelog\r\n  Listener: Pilot One\r\n  Session Started: 2026.09.14 22:27:51\r\n------------------------------------------------------------\r\n[ 2026.09.14 23:14:14 ] (combat) <b>1022</b> to Example Rat\r\n";

fn other_log() -> String {
    OWN_LOG.replace("Pilot One", "Somebody Else")
}

async fn watching(
    mock: &Arc<Mock>,
) -> (
    Arc<App>,
    Arc<GamelogWatcher>,
    std::path::PathBuf,
    std::path::PathBuf,
    uuid::Uuid,
) {
    let (app, dir, id) = signed_in(mock).await;
    let scope = Arc::new(Mutex::new(None));
    app.enable_module("pilotstats", consenting_browser(mock, scope))
        .await
        .unwrap();
    let app = Arc::new(app);
    let logs = dir.join("Gamelogs");
    std::fs::create_dir_all(&logs).unwrap();
    let watcher = GamelogWatcher::with_default_folder(Arc::clone(&app), &dir, Some(logs.clone()));
    watcher.set_enabled(id, true).unwrap();
    (app, watcher, dir, logs, id)
}

fn uploads(mock: &Mock) -> Vec<String> {
    mock.uploads.lock().expect("lock").clone()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watcher_sends_own_new_and_grown_logs_only() {
    let mock = spawn_mock(false);
    let (_app, watcher, dir, logs, id) = watching(&mock).await;
    std::fs::write(logs.join("20260914_222751_1.txt"), OWN_LOG).unwrap();
    std::fs::write(logs.join("20260914_222752_2.txt"), other_log()).unwrap();
    std::fs::write(logs.join("notes.md"), "not a log").unwrap();
    std::fs::write(
        logs.join("20260914_222753_3.txt"),
        "just text\nno header\n1\n2\n3\n4\n5\n",
    )
    .unwrap();

    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::Watching, "{status:?}");
    assert_eq!(status.sent, 1);
    assert_eq!(uploads(&mock), vec!["20260914_222751_1.txt"]);
    let body = mock.last_upload.lock().expect("lock").clone().unwrap();
    assert!(body.contains("Listener: Pilot One"));

    // Nothing changed: nothing sent.
    let status = watcher.scan_once(id).await;
    assert_eq!(status.sent, 0);
    assert_eq!(uploads(&mock).len(), 1);

    // The log grows: sent again, and Pilot Stats updates the session.
    let grown = format!("{OWN_LOG}[ 2026.09.14 23:20:00 ] (combat) <b>500</b> to Example Rat\r\n");
    std::fs::write(logs.join("20260914_222751_1.txt"), grown).unwrap();
    let status = watcher.scan_once(id).await;
    assert_eq!(status.sent, 1);
    assert_eq!(uploads(&mock).len(), 2);

    let view = watcher.view(id);
    assert!(view.enabled);
    assert_eq!(view.recent[0].result, "updated");
    assert_eq!(view.recent[1].result, "created");
    assert_eq!(
        view.recent[0].session_path.as_deref(),
        Some("/pilotstats/session/1/")
    );
    // Skipped files are remembered but not listed.
    assert_eq!(view.recent.len(), 2);

    // State survives a restart and still holds no token or log text.
    let raw = std::fs::read_to_string(dir.join("gamelogs.json")).unwrap();
    assert!(raw.contains("20260914_222752_2.txt"));
    assert!(raw.contains("other_character"));
    assert!(!raw.contains("example-access-token"));
    assert!(!raw.contains("combat"));
    let settings = std::fs::read_to_string(dir.join("watcher.json")).unwrap();
    assert!(settings.contains("\"enabled\": true"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watcher_skips_old_logs_unless_asked() {
    let mock = spawn_mock(false);
    let (_app, watcher, dir, logs, id) = watching(&mock).await;
    let path = logs.join("20260101_000000_1.txt");
    std::fs::write(&path, OWN_LOG).unwrap();
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(10 * 24 * 3600);
    std::fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(old)
        .unwrap();
    assert_eq!(watcher.scan_once(id).await.sent, 0);
    watcher.set_include_older(id, true).unwrap();
    assert_eq!(watcher.scan_once(id).await.sent, 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watcher_waits_when_throttled_and_stops_when_turned_off() {
    let mock = spawn_mock(false);
    let (app, watcher, dir, logs, id) = watching(&mock).await;
    std::fs::write(logs.join("20260914_222751_1.txt"), OWN_LOG).unwrap();

    mock.throttle_uploads.store(true, Ordering::SeqCst);
    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::Throttled);
    assert!(status.retry_at.unwrap() > chrono::Utc::now() + chrono::Duration::seconds(20));
    // While throttled, the next scan sends nothing, even once the server would accept.
    mock.throttle_uploads.store(false, Ordering::SeqCst);
    let calls = mock.module_calls.load(Ordering::SeqCst);
    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::Throttled);
    assert_eq!(mock.module_calls.load(Ordering::SeqCst), calls);
    // The failed upload was not recorded, so it goes once the wait is over.
    assert!(watcher.view(id).recent.is_empty());

    // Pause stops everything.
    watcher.set_enabled(id, true).unwrap(); // clears the wait
    watcher.set_paused(true);
    assert_eq!(watcher.scan_once(id).await.state, WatchState::Paused);
    watcher.set_paused(false);
    assert_eq!(watcher.scan_once(id).await.sent, 1);

    // Turning Pilot Stats off in the app stops uploads at once.
    app.disable_module("pilotstats").await.unwrap();
    std::fs::write(logs.join("20260914_222759_9.txt"), OWN_LOG).unwrap();
    let before = uploads(&mock).len();
    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::ModuleOff);
    assert_eq!(uploads(&mock).len(), before);
    // And automatic upload cannot be turned on while the module is off.
    assert!(watcher.set_enabled(id, true).is_err());
    watcher.set_enabled(id, false).unwrap();
    assert_eq!(watcher.scan_once(id).await.state, WatchState::Off);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn watcher_reports_a_missing_folder_and_a_lost_scope() {
    let mock = spawn_mock(false);
    let (app, watcher, dir, logs, id) = watching(&mock).await;
    std::fs::remove_dir_all(&logs).unwrap();
    assert_eq!(watcher.scan_once(id).await.state, WatchState::FolderMissing);
    assert!(watcher.set_folder(id, Some(dir.join("nope"))).is_err());
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("20260914_222751_1.txt"), OWN_LOG).unwrap();

    // A new grant without the scope: the watcher asks for consent, sends nothing.
    app.sign_out().await.unwrap();
    app.sign_in(denying_or_plain(&mock)).await.unwrap();
    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::NeedsConsent, "{status:?}");
    assert!(uploads(&mock).is_empty());

    // Signed out: says so, sends nothing.
    app.sign_out().await.unwrap();
    watcher.set_enabled(id, true).unwrap();
    let status = watcher.scan_once(id).await;
    assert_eq!(status.state, WatchState::SignedOut, "{status:?}");
    assert!(uploads(&mock).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn openid_configuration_at_the_slash_path_is_found_without_following_redirects() {
    let mock = spawn_mock(false);
    mock.slash_metadata.store(true, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("aa-desktop-slash-{}", uuid::Uuid::new_v4()));
    let app = App::with_store(&dir, Arc::new(MemoryStore::new()), true).unwrap();
    app.set_allow_http_localhost(true).unwrap();
    let preview = app.preview_server(&mock.origin).await.unwrap();
    assert_eq!(preview.client_id, "example-desktop-public-client");
    let _ = std::fs::remove_dir_all(&dir);
}
