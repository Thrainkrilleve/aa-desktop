//! PKCE (RFC 7636) with the S256 method only.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use rand::rngs::OsRng;
use rand::RngCore;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

pub fn new_verifier() -> String {
    random_token(32)
}

pub fn new_opaque() -> String {
    random_token(32)
}

fn random_token(nbytes: usize) -> String {
    let mut bytes = vec![0u8; nbytes];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

pub fn code_challenge_s256(verifier: &str) -> String {
    let digest = Sha256::digest(verifier.as_bytes());
    URL_SAFE_NO_PAD.encode(digest)
}

pub fn constant_time_eq(left: &str, right: &str) -> bool {
    let left = left.as_bytes();
    let right = right.as_bytes();
    if left.len() != right.len() {
        return false;
    }
    bool::from(left.ct_eq(right))
}

pub const CHALLENGE_METHOD: &str = "S256";

#[cfg(test)]
mod tests {
    use super::{code_challenge_s256, constant_time_eq, new_verifier, CHALLENGE_METHOD};

    #[test]
    fn matches_the_rfc_7636_vector() {
        let verifier = "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk";
        let challenge = code_challenge_s256(verifier);
        assert_eq!(challenge, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert_eq!(CHALLENGE_METHOD, "S256");
    }

    #[test]
    fn verifier_is_43_unpadded_base64url_characters() {
        let verifier = new_verifier();
        assert_eq!(verifier.len(), 43);
        assert!(verifier
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'));
        assert_ne!(code_challenge_s256(&verifier), verifier);
    }

    #[test]
    fn constant_time_compare_checks_the_whole_value() {
        assert!(constant_time_eq("state-value", "state-value"));
        assert!(!constant_time_eq("state-value", "state-valuE"));
        assert!(!constant_time_eq("short", "longer"));
    }
}
