//! Loopback OAuth redirect listener.
//!
//! Binds `127.0.0.1` on a port the OS assigns. Accepts `GET /callback` once.
//! A browser may request `/favicon.ico` first; those requests get a static
//! 404 and do not consume the callback. The response body never includes
//! the query string.

use crate::pkce::constant_time_eq;
use std::io::{Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::time::{Duration, Instant};

const MAX_REQUEST: usize = 8192;
const MAX_STRAY: usize = 8;
const PAGE: &str = "<!DOCTYPE html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>AA Desktop</title></head>\n<body><p>You can close this tab and return to AA Desktop.</p></body>\n</html>\n";

#[derive(Debug)]
pub struct Loopback {
    listener: TcpListener,
    port: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Callback {
    pub code: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LoopbackError {
    Bind,
    Timeout,
    InvalidRequest,
    WrongHost,
    Rejected,
    MissingCode,
    ProviderDenied,
    Io,
}

impl Loopback {
    pub fn bind() -> Result<Self, LoopbackError> {
        let listener = TcpListener::bind(SocketAddr::from((Ipv4Addr::LOCALHOST, 0)))
            .map_err(|_| LoopbackError::Bind)?;
        listener
            .set_nonblocking(true)
            .map_err(|_| LoopbackError::Bind)?;
        let port = listener
            .local_addr()
            .map_err(|_| LoopbackError::Bind)?
            .port();
        let ip = listener.local_addr().map_err(|_| LoopbackError::Bind)?.ip();
        if ip != IpAddr::V4(Ipv4Addr::LOCALHOST) {
            return Err(LoopbackError::Bind);
        }
        Ok(Self { listener, port })
    }

    pub fn port(&self) -> u16 {
        self.port
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://127.0.0.1:{}/callback", self.port())
    }

    pub fn wait(self, expected_state: &str, timeout: Duration) -> Result<Callback, LoopbackError> {
        let deadline = Instant::now() + timeout;
        let mut stray = 0usize;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(LoopbackError::Timeout);
            }
            match self.listener.accept() {
                Ok((stream, addr)) => {
                    if addr.ip() != IpAddr::V4(Ipv4Addr::LOCALHOST) {
                        return Err(LoopbackError::Rejected);
                    }
                    match handle_stream(stream, expected_state, self.port) {
                        Ok(Outcome::Callback(callback)) => return Ok(callback),
                        Ok(Outcome::Stray) => {
                            stray += 1;
                            if stray > MAX_STRAY {
                                return Err(LoopbackError::Rejected);
                            }
                        }
                        Err(error) => return Err(error),
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(20));
                }
                Err(_) => return Err(LoopbackError::Io),
            }
        }
    }
}

enum Outcome {
    Callback(Callback),
    Stray,
}

fn handle_stream(
    mut stream: TcpStream,
    expected_state: &str,
    port: u16,
) -> Result<Outcome, LoopbackError> {
    // The listener is nonblocking so accept can time out. On macOS and other
    // BSD stacks the accepted socket inherits that flag. Linux does not.
    // A nonblocking read returns before the browser writes the redirect and
    // the login is aborted. Force a blocking socket, then apply the read timeout.
    stream
        .set_nonblocking(false)
        .map_err(|_| LoopbackError::Io)?;
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .map_err(|_| LoopbackError::Io)?;
    let raw = read_headers(&mut stream)?;
    let outcome = match parse_callback(&raw, expected_state, port) {
        Ok(callback) => Outcome::Callback(callback),
        Err(LoopbackError::InvalidRequest) => Outcome::Stray,
        Err(error) => return write_page(&mut stream).and(Err(error)),
    };
    write_page(&mut stream)?;
    Ok(outcome)
}

fn read_headers(stream: &mut TcpStream) -> Result<String, LoopbackError> {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        if buf.len() > MAX_REQUEST {
            return Err(LoopbackError::Rejected);
        }
        match stream.read(&mut tmp) {
            Ok(0) => break,
            Ok(count) => {
                buf.extend_from_slice(&tmp[..count]);
                if buf.windows(4).any(|window| window == b"\r\n\r\n") {
                    break;
                }
            }
            Err(error)
                if error.kind() == std::io::ErrorKind::WouldBlock
                    || error.kind() == std::io::ErrorKind::TimedOut =>
            {
                return Err(LoopbackError::Timeout);
            }
            Err(_) => return Err(LoopbackError::Io),
        }
    }
    String::from_utf8(buf).map_err(|_| LoopbackError::InvalidRequest)
}

pub fn parse_callback(
    raw: &str,
    expected_state: &str,
    port: u16,
) -> Result<Callback, LoopbackError> {
    let header = raw
        .split_once("\r\n\r\n")
        .map(|(head, _)| head)
        .unwrap_or(raw);
    let mut lines = header.split("\r\n");
    let request_line = lines.next().ok_or(LoopbackError::InvalidRequest)?;
    let mut parts = request_line.split(' ');
    let method = parts.next().ok_or(LoopbackError::InvalidRequest)?;
    let target = parts.next().ok_or(LoopbackError::InvalidRequest)?;
    let version = parts.next().ok_or(LoopbackError::InvalidRequest)?;
    if parts.next().is_some() || !version.starts_with("HTTP/1.") {
        return Err(LoopbackError::InvalidRequest);
    }
    if method != "GET" {
        return Err(LoopbackError::Rejected);
    }

    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if path != "/callback" {
        return Err(LoopbackError::InvalidRequest);
    }

    let expected_host = format!("127.0.0.1:{port}");
    let mut host: Option<&str> = None;
    for line in lines {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        if name.eq_ignore_ascii_case("host") {
            if host.is_some() {
                return Err(LoopbackError::WrongHost);
            }
            host = Some(value.trim());
        }
    }
    match host {
        Some(value) if constant_time_eq(value, &expected_host) => {}
        _ => return Err(LoopbackError::WrongHost),
    }

    let pairs = form_urlencoded_pairs(query)?;
    if pairs.iter().any(|(key, _)| key == "error") {
        return Err(LoopbackError::ProviderDenied);
    }
    let state = required_once(&pairs, "state")?;
    if !constant_time_eq(state, expected_state) {
        return Err(LoopbackError::Rejected);
    }
    let code = required_once(&pairs, "code")?;
    if !valid_code(code) {
        return Err(LoopbackError::MissingCode);
    }
    Ok(Callback {
        code: code.to_string(),
    })
}

fn required_once<'a>(pairs: &'a [(String, String)], name: &str) -> Result<&'a str, LoopbackError> {
    let mut found: Option<&str> = None;
    for (key, value) in pairs {
        if key == name {
            if found.is_some() {
                return Err(LoopbackError::Rejected);
            }
            found = Some(value);
        }
    }
    found.ok_or(LoopbackError::MissingCode)
}

fn valid_code(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 512
        && code
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '.' | '_' | '~'))
}

fn form_urlencoded_pairs(query: &str) -> Result<Vec<(String, String)>, LoopbackError> {
    let mut pairs = Vec::new();
    if query.is_empty() {
        return Ok(pairs);
    }
    for part in query.split('&') {
        let (key, value) = part.split_once('=').unwrap_or((part, ""));
        let key = decode_component(key)?;
        let value = decode_component(value)?;
        pairs.push((key, value));
    }
    Ok(pairs)
}

fn decode_component(input: &str) -> Result<String, LoopbackError> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => return Err(LoopbackError::Rejected),
            b'%' => {
                if index + 2 >= bytes.len() {
                    return Err(LoopbackError::Rejected);
                }
                let hex = std::str::from_utf8(&bytes[index + 1..index + 3])
                    .map_err(|_| LoopbackError::Rejected)?;
                let value = u8::from_str_radix(hex, 16).map_err(|_| LoopbackError::Rejected)?;
                if value == 0 {
                    return Err(LoopbackError::Rejected);
                }
                out.push(value);
                index += 3;
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| LoopbackError::Rejected)
}

fn write_page(stream: &mut TcpStream) -> Result<(), LoopbackError> {
    let body = static_response(200);
    stream.write_all(&body).map_err(|_| LoopbackError::Io)?;
    let _ = stream.flush();
    Ok(())
}

fn static_response(status: u16) -> Vec<u8> {
    let reason = if status == 200 { "OK" } else { "Not Found" };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\r\n",
        PAGE.len()
    );
    let mut bytes = head.into_bytes();
    bytes.extend_from_slice(PAGE.as_bytes());
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::time::Duration;

    fn request(target: &str, host: &str) -> String {
        format!("GET {target} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n")
    }

    #[test]
    fn accepts_a_matching_callback_and_does_not_echo_it() {
        let host = "127.0.0.1:43123";
        let raw = request(
            "/callback?code=abcDEF123&state=state-value&extra=nope",
            host,
        );
        let callback = parse_callback(&raw, "state-value", 43123).unwrap();
        assert_eq!(callback.code, "abcDEF123");
        let page = String::from_utf8(static_response(200)).unwrap();
        assert!(!page.contains("abcDEF123"));
        assert!(!page.contains("state-value"));
        assert!(!page.contains("nope"));
    }

    #[test]
    fn rejects_state_mismatch_post_wrong_path_and_wrong_host() {
        let host = "127.0.0.1:43123";
        let bad_state = request("/callback?code=abc&state=other", host);
        assert_eq!(
            parse_callback(&bad_state, "state-value", 43123),
            Err(LoopbackError::Rejected)
        );
        let post =
            format!("POST /callback?code=abc&state=state-value HTTP/1.1\r\nHost: {host}\r\n\r\n");
        assert_eq!(
            parse_callback(&post, "state-value", 43123),
            Err(LoopbackError::Rejected)
        );
        let favicon = request("/favicon.ico", host);
        assert_eq!(
            parse_callback(&favicon, "state-value", 43123),
            Err(LoopbackError::InvalidRequest)
        );
        let wrong_host = request("/callback?code=abc&state=state-value", "localhost:43123");
        assert_eq!(
            parse_callback(&wrong_host, "state-value", 43123),
            Err(LoopbackError::WrongHost)
        );
    }

    #[test]
    fn rejects_duplicate_state_and_provider_error_without_echo() {
        let host = "127.0.0.1:9";
        let dup = request(
            "/callback?code=abc&state=state-value&state=state-value",
            host,
        );
        assert!(parse_callback(&dup, "state-value", 9).is_err());
        let denied = request("/callback?error=access_denied&state=state-value", host);
        assert_eq!(
            parse_callback(&denied, "state-value", 9),
            Err(LoopbackError::ProviderDenied)
        );
    }

    #[test]
    fn listener_is_loopback_and_one_callback_ends_it() {
        let loopback = Loopback::bind().unwrap();
        let port = loopback.port();
        let uri = loopback.redirect_uri();
        assert!(uri.starts_with(&format!("http://127.0.0.1:{port}/callback")));
        let handle =
            std::thread::spawn(move || loopback.wait("state-value", Duration::from_secs(3)));

        let favicon = TcpStream::connect(("127.0.0.1", port)).unwrap();
        favicon
            .set_write_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut favicon = favicon;
        write!(
            favicon,
            "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut ignored = String::new();
        favicon.read_to_string(&mut ignored).unwrap();
        assert!(ignored.contains("200") || ignored.contains("You can close this tab"));
        assert!(!ignored.contains("favicon"));

        let mut callback = TcpStream::connect(("127.0.0.1", port)).unwrap();
        // The server must already be blocked in read. A nonblocking accepted
        // socket would fail this pause on macOS.
        std::thread::sleep(Duration::from_millis(150));
        write!(
            callback,
            "GET /callback?code=from-browser&state=state-value HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        )
        .unwrap();
        let mut page = String::new();
        callback.read_to_string(&mut page).unwrap();
        assert!(!page.contains("from-browser"));
        assert!(!page.contains("state-value"));

        let result = handle.join().unwrap().unwrap();
        assert_eq!(result.code, "from-browser");
    }
}
