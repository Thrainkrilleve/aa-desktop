//! Refresh-token storage.
//!
//! The OS keychain is the only persistent store. If it is not available the
//! caller keeps the token in memory for the session and says so. This module
//! never writes a token to a file.

const SERVICE: &str = "com.example.aadesktop.refresh";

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

pub struct OsKeychain;

impl RefreshTokenStore for OsKeychain {
    fn get(&self, profile_id: &str) -> Result<Option<String>, KeychainError> {
        let entry = entry(profile_id)?;
        match entry.get_password() {
            Ok(value) => Ok(Some(value)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(error) => Err(map_error(error)),
        }
    }

    fn set(&self, profile_id: &str, token: &str) -> Result<(), KeychainError> {
        if token.is_empty() {
            return Err(KeychainError::Failed("empty refresh token".to_string()));
        }
        entry(profile_id)?.set_password(token).map_err(map_error)
    }

    fn delete(&self, profile_id: &str) -> Result<(), KeychainError> {
        match entry(profile_id)?.delete_credential() {
            Ok(()) => Ok(()),
            Err(keyring::Error::NoEntry) => Ok(()),
            Err(error) => Err(map_error(error)),
        }
    }
}

fn entry(profile_id: &str) -> Result<keyring::Entry, KeychainError> {
    if !valid_profile_id(profile_id) {
        return Err(KeychainError::Failed("invalid profile id".to_string()));
    }
    keyring::Entry::new(SERVICE, profile_id).map_err(map_error)
}

fn valid_profile_id(value: &str) -> bool {
    let Ok(parsed) = uuid::Uuid::parse_str(value) else {
        return false;
    };
    parsed.get_version_num() == 4 || parsed.get_version_num() == 7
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

    #[test]
    fn service_name_has_no_account_name() {
        assert_eq!(SERVICE, "com.example.aadesktop.refresh");
        assert!(!valid_profile_id("pilot"));
        assert!(valid_profile_id("00000000-0000-4000-8000-000000000001"));
    }
}
