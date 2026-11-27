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

fn connect_message(url: &Url) -> String {
    format!(
        "could not connect to {}",
        url.host_str().unwrap_or("the server")
    )
}
