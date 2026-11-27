//! Redact credentials before anything is logged or copied into diagnostics.

use regex::Regex;
use std::sync::OnceLock;

fn patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"(?i)(access_token|refresh_token|id_token|code_verifier|client_secret|code)=([^&\s]+)",
            r"(?i)bearer\s+[A-Za-z0-9._~+/-]+=*",
            r"eyJ[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+\.[A-Za-z0-9_-]+",
        ]
        .into_iter()
        .map(|pattern| Regex::new(pattern).expect("redaction pattern compiles"))
        .collect()
    })
}

pub fn redact(input: &str) -> String {
    let mut text = patterns()[0]
        .replace_all(input, "$1=[redacted]")
        .into_owned();
    text = patterns()[1]
        .replace_all(&text, "Bearer [redacted]")
        .into_owned();
    text = patterns()[2]
        .replace_all(&text, "[redacted-jwt]")
        .into_owned();
    text
}

#[cfg(test)]
mod tests {
    use super::redact;

    #[test]
    fn strips_tokens_codes_and_jwts() {
        let raw = concat!(
            "GET /callback?code=abc123&state=xyz HTTP/1.1\n",
            "Authorization: Bearer example-access-token\n",
            "refresh_token=example-refresh-token access_token=example-access\n",
            "eyJhbGciOiJSUzI1NiJ9.eyJzdWIiOiIxIn0.signature\n",
        );
        let cleaned = redact(raw);
        assert!(!cleaned.contains("abc123"));
        assert!(!cleaned.contains("example-access-token"));
        assert!(!cleaned.contains("example-refresh-token"));
        assert!(!cleaned.contains("example-access"));
        assert!(!cleaned.contains("eyJhbGci"));
        assert!(cleaned.contains("code=[redacted]"));
        assert!(cleaned.contains("Bearer [redacted]"));
    }
}
