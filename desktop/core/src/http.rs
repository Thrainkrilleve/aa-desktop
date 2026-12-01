//! HTTP calls the core makes. Redirects are refused. Bodies are capped.

use crate::CoreError;
use futures_util::StreamExt;
use reqwest::redirect::Policy;
use reqwest::{Client, Method, Response, StatusCode};
use std::time::Duration;
use url::Url;

pub const DISCOVERY_LIMIT: usize = 256 * 1024;
pub const API_LIMIT: usize = 1024 * 1024;

pub fn client() -> Result<Client, CoreError> {
    Client::builder()
        .redirect(Policy::none())
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(20))
        .user_agent("aa-desktop/0.1")
        .build()
        .map_err(|_| CoreError::msg("the HTTP client could not be created"))
}

pub async fn get_bytes(http: &Client, url: &Url, limit: usize) -> Result<Vec<u8>, CoreError> {
    let response = http
        .get(url.clone())
        .send()
        .await
        .map_err(|_| CoreError::msg(connect_message(url)))?;
    read_limited(response, limit, true).await
}

pub async fn send_form(
    http: &Client,
    url: &Url,
    form: &[(&str, &str)],
    bearer: Option<&str>,
    limit: usize,
) -> Result<(StatusCode, Vec<u8>), CoreError> {
    let mut request = http.request(Method::POST, url.clone());
    if let Some(token) = bearer {
        request = request.bearer_auth(token);
    }
    let response = request
        .form(form)
        .send()
        .await
        .map_err(|_| CoreError::msg(connect_message(url)))?;
    let status = response.status();
    let body = read_limited(response, limit, false).await?;
    Ok((status, body))
}

pub async fn get_authed(
    http: &Client,
    url: &Url,
    bearer: &str,
    limit: usize,
) -> Result<Vec<u8>, CoreError> {
    let response = http
        .get(url.clone())
        .bearer_auth(bearer)
        .send()
        .await
        .map_err(|_| CoreError::msg(connect_message(url)))?;
    read_limited(response, limit, true).await
}

/// A module call's answer before the core interprets it.
pub struct ModuleReply {
    pub status: StatusCode,
    pub retry_after: Option<String>,
    pub json: bool,
    pub body: Vec<u8>,
}

/// Send one module call with a bearer token. Redirects are refused (the
/// client never follows them). Uploads get a longer timeout than the default.
pub async fn send_module(
    http: &Client,
    method: crate::modules::ModuleMethod,
    url: &Url,
    bearer: &str,
    body: &crate::modules::ModuleBody,
    limit: usize,
) -> Result<ModuleReply, CoreError> {
    use crate::modules::{ModuleBody, ModuleMethod, MAX_MODULE_BODY};

    let method = match method {
        ModuleMethod::Get => Method::GET,
        ModuleMethod::Post => Method::POST,
        ModuleMethod::Put => Method::PUT,
        ModuleMethod::Delete => Method::DELETE,
    };
    let mut request = http
        .request(method, url.clone())
        .bearer_auth(bearer)
        .header(reqwest::header::ACCEPT, "application/json");
    match body {
        ModuleBody::None => {}
        ModuleBody::Json(value) => {
            let bytes = serde_json::to_vec(value)
                .map_err(|_| CoreError::msg("the request body could not be encoded"))?;
            if bytes.len() > MAX_MODULE_BODY {
                return Err(CoreError::msg("the request body is too large"));
            }
            request = request
                .header(reqwest::header::CONTENT_TYPE, "application/json")
                .body(bytes);
        }
        ModuleBody::File {
            field,
            file_name,
            bytes,
        } => {
            if bytes.len() > MAX_MODULE_BODY {
                return Err(CoreError::msg("the file is too large to send"));
            }
            let part = reqwest::multipart::Part::bytes(bytes.clone())
                .file_name(file_name.clone())
                .mime_str("text/plain")
                .map_err(|_| CoreError::msg("the file could not be attached"))?;
            request = request
                .multipart(reqwest::multipart::Form::new().part(field.clone(), part))
                .timeout(Duration::from_secs(120));
        }
    }
    let response = request
        .send()
        .await
        .map_err(|_| CoreError::msg(connect_message(url)))?;
    let status = response.status();
    let retry_after = response
        .headers()
        .get(reqwest::header::RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .map(str::to_string);
    let json = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(';')
                .next()
                .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("application/json"))
        });
    let body = read_limited(response, limit, false).await?;
    Ok(ModuleReply {
        status,
        retry_after,
        json,
        body,
    })
}

async fn read_limited(
    response: Response,
    limit: usize,
    require_success: bool,
) -> Result<Vec<u8>, CoreError> {
    let status = response.status();
    if status.is_redirection() {
        return Err(CoreError::msg(
            "the server redirected, and redirects to another address are refused",
        ));
    }
    if require_success && !status.is_success() {
        return Err(CoreError::msg(format!("the server returned HTTP {status}")));
    }
    if let Some(length) = response.content_length() {
        if length > limit as u64 {
            return Err(CoreError::msg("the server response was too large"));
        }
    }
    let mut body = Vec::new();
    let mut stream = response.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| CoreError::msg("the connection closed early"))?;
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(CoreError::msg("the server response was too large"));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// One request, status only. The body is not read and is not logged.
pub async fn probe_status(http: &Client, url: &Url) -> Result<u16, CoreError> {
    let response = http
        .get(url.clone())
        .send()
        .await
        .map_err(|_| CoreError::msg(connect_message(url)))?;
    Ok(response.status().as_u16())
}

fn connect_message(url: &Url) -> String {
    format!(
        "could not connect to {}",
        url.host_str().unwrap_or("the server")
    )
}
