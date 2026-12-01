//! Redact credentials before anything is logged or copied into diagnostics.

use regex::Regex;
use std::sync::OnceLock;

fn patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        [
            r"[A-Za-z0-9._%+\-]+@[A-Za-z0-9.\-]+\.[A-Za-z]{2,}",
            r#"(?i)"(character_?id|corporation_?id|alliance_?id)"\s*:\s*"?\d+"?"#,
            r"(?i)\b(character_?id|corporation_?id|alliance_?id)=\d+",
            r#"(?i)"(token|secret|password|api_key|apikey|authorization|code_verifier|client_secret|refresh_token|access_token|id_token)"\s*:\s*"[^"]*""#,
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
    let patterns = patterns();
    let mut text = patterns[0]
        .replace_all(input, "[redacted-email]")
        .into_owned();
    text = patterns[1]
        .replace_all(&text, "\"$1\": \"[redacted-id]\"")
        .into_owned();
    text = patterns[2]
        .replace_all(&text, "$1=[redacted-id]")
        .into_owned();
    text = patterns[3]
        .replace_all(&text, "\"$1\": \"[redacted]\"")
        .into_owned();
    text = patterns[4].replace_all(&text, "$1=[redacted]").into_owned();
    text = patterns[5]
        .replace_all(&text, "Bearer [redacted]")
        .into_owned();
    patterns[6]
        .replace_all(&text, "[redacted-jwt]")
        .into_owned()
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

    #[test]
    fn strips_emails_character_ids_and_secret_fields() {
        let raw = concat!(
            "pilot@example.com wrote in\n",
            "\"characterId\": 91234567\n",
            "\"character_id\": \"91234568\"\n",
            "\"corporationId\": 98123456\n",
            "\"allianceId\": 99000001\n",
            "characterId=91234569\n",
            "\"token\": \"example-chain-token\"\n",
            "\"password\": \"example-password\"\n",
            "\"client_secret\": \"example-client-secret\"\n",
            "name: Example Pilot\n",
            "system 30000142\n",
        );
        let cleaned = redact(raw);
        assert!(!cleaned.contains("pilot@example.com"));
        assert!(!cleaned.contains("91234567"));
        assert!(!cleaned.contains("91234568"));
        assert!(!cleaned.contains("98123456"));
        assert!(!cleaned.contains("99000001"));
        assert!(!cleaned.contains("91234569"));
        assert!(!cleaned.contains("example-chain-token"));
        assert!(!cleaned.contains("example-password"));
        assert!(!cleaned.contains("example-client-secret"));
        assert!(cleaned.contains("[redacted-email]"));
        assert!(cleaned.contains("[redacted-id]"));
        assert!(cleaned.contains("[redacted]"));
        assert!(cleaned.contains("Example Pilot"));
        assert!(cleaned.contains("30000142"));
    }
}
