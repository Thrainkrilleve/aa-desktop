//! Refresh-token storage.
//!
//! The OS keychain is the only persistent store. If it is not available the
//! caller keeps the token in memory for the session and says so. This module
//! never writes a token to a file.
//!
//! Windows Credential Manager rejects a blob larger than 2560 bytes
//! (`CRED_MAX_CREDENTIAL_BLOB_SIZE`). `keyring`'s `set_password` stores the
//! text as UTF-16LE, so a refresh token of about 1280 characters already
//! fails, and the sign-in then lives only until the app quits. Tokens are
//! stored here as raw UTF-8 secrets, split into chunks that stay under that
//! cap, and older single UTF-16 entries are still read.

const SERVICE: &str = "com.example.aadesktop.refresh";
/// One credential blob, under the Windows 2560-byte cap.
const BLOB_LIMIT: usize = 2000;
const HEADER_BUDGET: usize = 24;
const MAX_CHUNKS: usize = 8;
const MAGIC: &[u8] = b"aad2:";

#[derive(Debug)]
pub enum KeychainError {
    Unavailable,
    Failed(String),
}

pub trait RefreshTokenStore: Send + Sync {
    fn get(&self, profile_id: &str) -> Result<Option<String>, KeychainError>;
    fn set(&self, profile_id: &str, token: &str) -> Result<(), KeychainError>;
    fn delete(&self, profile_id: &str) -> Result<(), KeychainError>;
}

/// One named secret blob. The OS keychain is one of these; tests use a map.
trait SecretBlobs: Send + Sync {
    fn read_secret(&self, account: &str) -> Result<Option<Vec<u8>>, KeychainError>;
    fn write_secret(&self, account: &str, secret: &[u8]) -> Result<(), KeychainError>;
    fn delete_secret(&self, account: &str) -> Result<(), KeychainError>;
}

pub struct OsKeychain;

impl RefreshTokenStore for OsKeychain {
    fn get(&self, profile_id: &str) -> Result<Option<String>, KeychainError> {
        match load_token(self, profile_id) {
            Ok(value) => Ok(value),
            Err(error) => match entry(profile_id)?.get_password() {
                Ok(text) => Ok(Some(token_from_text(&text)?)),
                Err(keyring::Error::NoEntry) => Err(error),
                Err(err) => Err(map_error(err)),
            },
        }
    }

    fn set(&self, profile_id: &str, token: &str) -> Result<(), KeychainError> {
        save_token(self, profile_id, token)
    }

    fn delete(&self, profile_id: &str) -> Result<(), KeychainError> {
        delete_token(self, profile_id)
    }
}

impl SecretBlobs for OsKeychain {
    fn read_secret(&self, account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
        let entry = entry(account)?;
        match entry.get_secret() {
            Ok(bytes) => Ok(Some(bytes)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_error(error)),
        }
    }

    fn write_secret(&self, account: &str, secret: &[u8]) -> Result<(), KeychainError> {
        if secret.is_empty() || secret.len() > BLOB_LIMIT {
            return Err(KeychainError::Failed(
                "refresh token chunk does not fit in one credential".to_string(),
            ));
        }
        entry(account)?.set_secret(secret).map_err(map_error)
    }

    fn delete_secret(&self, account: &str) -> Result<(), KeychainError> {
        match entry(account)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(map_error(error)),
        }
    }
}

fn save_token(
    blobs: &impl SecretBlobs,
    profile_id: &str,
    token: &str,
) -> Result<(), KeychainError> {
    if !valid_profile_id(profile_id) {
        return Err(KeychainError::Failed("invalid profile id".to_string()));
    }
    let chunks = pack_token(token)?;
    // The first chunk is what a reader trusts. Write the rest first so a
    // crash cannot publish a header for chunks that were never stored.
    for (index, blob) in chunks.iter().enumerate().skip(1) {
        blobs.write_secret(&account(profile_id, index), blob)?;
    }
    blobs.write_secret(&account(profile_id, 0), &chunks[0])?;
    for index in chunks.len()..MAX_CHUNKS {
        blobs.delete_secret(&account(profile_id, index))?;
    }
    Ok(())
}

fn load_token(blobs: &impl SecretBlobs, profile_id: &str) -> Result<Option<String>, KeychainError> {
    if !valid_profile_id(profile_id) {
        return Err(KeychainError::Failed("invalid profile id".to_string()));
    }
    let Some(first) = blobs.read_secret(&account(profile_id, 0))? else {
        return Ok(None);
    };
    if first.starts_with(MAGIC) {
        let (_, count, _) = parse_chunk(&first)?;
        let mut parts = Vec::with_capacity(count);
        parts.push(first);
        for index in 1..count {
            let Some(blob) = blobs.read_secret(&account(profile_id, index))? else {
                return Err(KeychainError::Failed(
                    "the saved sign-in is incomplete".to_string(),
                ));
            };
            parts.push(blob);
        }
        return Ok(Some(unpack_token(&parts)?));
    }
    if let Some(text) = legacy_utf16(&first) {
        return Ok(Some(token_from_text(&text)?));
    }
    if let Ok(text) = std::str::from_utf8(&first) {
        if let Ok(token) = token_from_text(text) {
            return Ok(Some(token));
        }
    }
    Err(KeychainError::Failed(
        "the saved sign-in could not be read".to_string(),
    ))
}

/// A credential written by `set_password` comes back as text. That text is
/// either the refresh token itself, or the chunk header if the blob was
/// stored as UTF-16.
fn token_from_text(text: &str) -> Result<String, KeychainError> {
    if text.as_bytes().starts_with(MAGIC) {
        let (index, count, payload) = parse_chunk(text.as_bytes())?;
        if index != 0 || count != 1 {
            return Err(KeychainError::Failed(
                "the saved sign-in is incomplete".to_string(),
            ));
        }
        return String::from_utf8(payload.to_vec())
            .map_err(|_| KeychainError::Failed("the saved sign-in could not be read".to_string()));
    }
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return Err(KeychainError::Failed(
            "the saved sign-in could not be read".to_string(),
        ));
    }
    Ok(text.to_string())
}

fn delete_token(blobs: &impl SecretBlobs, profile_id: &str) -> Result<(), KeychainError> {
    if !valid_profile_id(profile_id) {
        return Err(KeychainError::Failed("invalid profile id".to_string()));
    }
    for index in 0..MAX_CHUNKS {
        blobs.delete_secret(&account(profile_id, index))?;
    }
    Ok(())
}

fn account(profile_id: &str, index: usize) -> String {
    if index == 0 {
        profile_id.to_string()
    } else {
        format!("{profile_id}.{index}")
    }
}

fn pack_token(token: &str) -> Result<Vec<Vec<u8>>, KeychainError> {
    if token.is_empty() {
        return Err(KeychainError::Failed("empty refresh token".to_string()));
    }
    let bytes = token.as_bytes();
    let payload_max = BLOB_LIMIT - HEADER_BUDGET;
    let count = bytes.len().div_ceil(payload_max).max(1);
    if count > MAX_CHUNKS {
        return Err(KeychainError::Failed(
            "refresh token is too large to store".to_string(),
        ));
    }
    let mut chunks = Vec::with_capacity(count);
    for index in 0..count {
        let start = index * payload_max;
        let end = (start + payload_max).min(bytes.len());
        let mut blob = format!("aad2:{index}:{count}:").into_bytes();
        blob.extend_from_slice(&bytes[start..end]);
        if blob.len() > BLOB_LIMIT {
            return Err(KeychainError::Failed(
                "refresh token chunk does not fit in one credential".to_string(),
            ));
        }
        chunks.push(blob);
    }
    Ok(chunks)
}

fn unpack_token(blobs: &[Vec<u8>]) -> Result<String, KeychainError> {
    if blobs.is_empty() {
        return Err(KeychainError::Failed(
            "the saved sign-in is incomplete".to_string(),
        ));
    }
    let mut payload = Vec::new();
    let mut expected = blobs.len();
    for (index, blob) in blobs.iter().enumerate() {
        let (got_index, count, part) = parse_chunk(blob)?;
        if index == 0 {
            expected = count;
            if count != blobs.len() {
                return Err(KeychainError::Failed(
                    "the saved sign-in is incomplete".to_string(),
                ));
            }
        }
        if got_index != index || count != expected {
            return Err(KeychainError::Failed(
                "the saved sign-in could not be read".to_string(),
            ));
        }
        payload.extend_from_slice(part);
    }
    String::from_utf8(payload)
        .map_err(|_| KeychainError::Failed("the saved sign-in could not be read".to_string()))
}

fn parse_chunk(blob: &[u8]) -> Result<(usize, usize, &[u8]), KeychainError> {
    let rest = blob
        .strip_prefix(MAGIC)
        .ok_or_else(|| KeychainError::Failed("the saved sign-in could not be read".to_string()))?;
    let text = std::str::from_utf8(rest)
        .map_err(|_| KeychainError::Failed("the saved sign-in could not be read".to_string()))?;
    let mut parts = text.splitn(3, ':');
    let index: usize = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| KeychainError::Failed("the saved sign-in could not be read".to_string()))?;
    let count: usize = parts
        .next()
        .and_then(|value| value.parse().ok())
        .ok_or_else(|| KeychainError::Failed("the saved sign-in could not be read".to_string()))?;
    let payload = parts
        .next()
        .ok_or_else(|| KeychainError::Failed("the saved sign-in could not be read".to_string()))?;
    if count == 0 || count > MAX_CHUNKS || index >= count {
        return Err(KeychainError::Failed(
            "the saved sign-in could not be read".to_string(),
        ));
    }
    Ok((index, count, payload.as_bytes()))
}

/// A credential written by `set_password`: UTF-16LE, no header.
fn legacy_utf16(blob: &[u8]) -> Option<String> {
    if blob.len() < 2 || blob.len() % 2 != 0 {
        return None;
    }
    if !blob.chunks_exact(2).all(|pair| pair[1] == 0) {
        return None;
    }
    let units: Vec<u16> = blob
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let text = String::from_utf16(&units).ok()?;
    if text.is_empty() || text.chars().any(char::is_whitespace) {
        return None;
    }
    Some(text)
}

fn entry(account: &str) -> Result<keyring::Entry, KeychainError> {
    if !valid_account(account) {
        return Err(KeychainError::Failed("invalid profile id".to_string()));
    }
    keyring::Entry::new(SERVICE, account).map_err(map_error)
}

fn valid_profile_id(value: &str) -> bool {
    valid_uuid(value)
}

fn valid_account(value: &str) -> bool {
    let (id, index) = match value.split_once('.') {
        Some((id, index)) => (id, Some(index)),
        None => (value, None),
    };
    if !valid_uuid(id) {
        return false;
    }
    match index {
        None => true,
        Some(index) => {
            let Ok(parsed) = index.parse::<usize>() else {
                return false;
            };
            (1..MAX_CHUNKS).contains(&parsed) && index == parsed.to_string()
        }
    }
}

fn valid_uuid(value: &str) -> bool {
    let Ok(parsed) = uuid::Uuid::parse_str(value) else {
        return false;
    };
    parsed.get_version_num() == 4 || parsed.get_version_num() == 7
}

impl std::fmt::Display for KeychainError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unavailable => write!(formatter, "the OS keychain is not available"),
            Self::Failed(text) => write!(formatter, "{text}"),
        }
    }
}

/// Ask the OS keychain for a sentinel account. A missing entry means the
/// keychain answered. The stored bytes are never returned.
pub fn probe_os_keychain() -> Result<(), KeychainError> {
    const PROBE: &str = "00000000-0000-4000-8000-000000000001";
    let entry = entry(PROBE)?;
    match entry.get_secret() {
        Ok(_) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(error) => Err(map_error(error)),
    }
}

fn map_error(error: keyring::Error) -> KeychainError {
    match error {
        keyring::Error::NoStorageAccess(_) | keyring::Error::PlatformFailure(_) => {
            KeychainError::Unavailable
        }
        other => KeychainError::Failed(other.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::sync::Mutex;

    struct MapBlobs {
        items: Mutex<HashMap<String, Vec<u8>>>,
    }

    impl SecretBlobs for MapBlobs {
        fn read_secret(&self, account: &str) -> Result<Option<Vec<u8>>, KeychainError> {
            Ok(self.items.lock().expect("blobs").get(account).cloned())
        }

        fn write_secret(&self, account: &str, secret: &[u8]) -> Result<(), KeychainError> {
            assert!(
                secret.len() <= BLOB_LIMIT,
                "blob {} exceeds the Windows credential cap",
                secret.len()
            );
            self.items
                .lock()
                .expect("blobs")
                .insert(account.to_string(), secret.to_vec());
            Ok(())
        }

        fn delete_secret(&self, account: &str) -> Result<(), KeychainError> {
            self.items.lock().expect("blobs").remove(account);
            Ok(())
        }
    }

    #[test]
    fn service_name_has_no_account_name() {
        assert_eq!(SERVICE, "com.example.aadesktop.refresh");
        assert!(!valid_profile_id("pilot"));
        assert!(valid_profile_id("00000000-0000-4000-8000-000000000001"));
        assert!(valid_account("00000000-0000-4000-8000-000000000001.2"));
        assert!(!valid_account("00000000-0000-4000-8000-000000000001.0"));
    }

    #[test]
    fn utf16_passwords_hit_the_windows_cap_before_raw_chunks_do() {
        // set_password would store this as UTF-16LE: 1500 chars → 3000 bytes,
        // which is past CRED_MAX_CREDENTIAL_BLOB_SIZE (2560). The sign-in
        // used to stay in memory only, so the next launch had to log in again.
        let token = "a".repeat(1500);
        assert!(token.encode_utf16().count() * 2 > 2560);
        let chunks = pack_token(&token).unwrap();
        assert_eq!(chunks.len(), 1);
        assert!(chunks.iter().all(|blob| blob.len() <= BLOB_LIMIT));
        assert!(chunks[0].len() < 2560);
    }

    #[test]
    fn a_large_token_round_trips_in_chunks_under_the_windows_cap() {
        let id = "00000000-0000-4000-8000-000000000001";
        let store = MapBlobs {
            items: Mutex::new(HashMap::new()),
        };
        let token = format!("refresh-{}", "b".repeat(4500));
        save_token(&store, id, &token).unwrap();
        let saved = store.items.lock().expect("blobs").clone();
        assert!(saved.len() > 1, "a 4500-byte token must be split");
        assert!(saved.values().all(|blob| blob.len() <= BLOB_LIMIT));
        assert_eq!(
            load_token(&store, id).unwrap().as_deref(),
            Some(token.as_str())
        );

        let legacy: Vec<u8> = "example-refresh-token"
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        store
            .items
            .lock()
            .expect("blobs")
            .insert(id.to_string(), legacy);
        assert_eq!(
            load_token(&store, id).unwrap().as_deref(),
            Some("example-refresh-token")
        );
        let packed: Vec<u8> = "aad2:0:1:example-refresh-token"
            .encode_utf16()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        store
            .items
            .lock()
            .expect("blobs")
            .insert(id.to_string(), packed);
        assert_eq!(
            load_token(&store, id).unwrap().as_deref(),
            Some("example-refresh-token")
        );

        delete_token(&store, id).unwrap();
        assert!(load_token(&store, id).unwrap().is_none());
        assert!(store.items.lock().expect("blobs").is_empty());
    }
}
