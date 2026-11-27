//! Server profiles on disk.
//!
//! The file holds names and URLs only. Refresh tokens never have a field
//! here, and the writer refuses to be pointed at a path outside the app
//! config directory it was given.

use crate::url_policy::ServerOrigin;
use crate::CoreError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerProfile {
    pub id: Uuid,
    pub display_name: String,
    pub base_url: String,
    pub host_unicode: String,
    pub host_ascii: String,
    pub mixed_script: bool,
    pub development: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Disk {
    version: u32,
    active_id: Option<Uuid>,
    servers: Vec<ServerProfile>,
}

#[derive(Debug, Clone)]
pub struct ProfileStore {
    path: PathBuf,
    active_id: Option<Uuid>,
    servers: Vec<ServerProfile>,
}

impl ProfileStore {
    pub fn load(directory: &Path) -> Result<Self, CoreError> {
        fs::create_dir_all(directory)
            .map_err(|_| CoreError::msg("could not create the app config directory"))?;
        let path = directory.join("servers.json");
        if !path.exists() {
            return Ok(Self {
                path,
                active_id: None,
                servers: Vec::new(),
            });
        }
        let bytes =
            fs::read(&path).map_err(|_| CoreError::msg("could not read the server list"))?;
        let disk: Disk = serde_json::from_slice(&bytes)
            .map_err(|_| CoreError::msg("the server list is not a version this app can read"))?;
        if disk.version != 1 {
            return Err(CoreError::msg(
                "the server list is from a different app version and was left unchanged",
            ));
        }
        Ok(Self {
            path,
            active_id: disk.active_id,
            servers: disk.servers,
        })
    }

    pub fn servers(&self) -> &[ServerProfile] {
        &self.servers
    }

    pub fn active_id(&self) -> Option<Uuid> {
        self.active_id
    }

    pub fn active(&self) -> Option<&ServerProfile> {
        self.active_id
            .and_then(|id| self.servers.iter().find(|server| server.id == id))
    }

    pub fn insert(&mut self, name: &str, origin: ServerOrigin) -> Result<ServerProfile, CoreError> {
        let display_name = clean_name(name)?;
        if self
            .servers
            .iter()
            .any(|server| server.base_url == origin.base_url)
        {
            return Err(CoreError::msg("that server is already in the list"));
        }
        let profile = ServerProfile {
            id: Uuid::new_v4(),
            display_name,
            base_url: origin.base_url,
            host_unicode: origin.host_unicode,
            host_ascii: origin.host_ascii,
            mixed_script: origin.mixed_script,
            development: origin.development,
            created_at: Utc::now(),
        };
        self.servers.push(profile.clone());
        self.active_id = Some(profile.id);
        self.save()?;
        Ok(profile)
    }

    pub fn remove(&mut self, id: Uuid) -> Result<Option<ServerProfile>, CoreError> {
        let index = self
            .servers
            .iter()
            .position(|server| server.id == id)
            .ok_or_else(|| CoreError::msg("that server is not in the list"))?;
        let removed = self.servers.remove(index);
        if self.active_id == Some(id) {
            self.active_id = self.servers.first().map(|server| server.id);
        }
        self.save()?;
        Ok(Some(removed))
    }

    pub fn select(&mut self, id: Uuid) -> Result<(), CoreError> {
        if !self.servers.iter().any(|server| server.id == id) {
            return Err(CoreError::msg("that server is not in the list"));
        }
        self.active_id = Some(id);
        self.save()
    }

    fn save(&self) -> Result<(), CoreError> {
        let disk = Disk {
            version: 1,
            active_id: self.active_id,
            servers: self.servers.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&disk)
            .map_err(|_| CoreError::msg("could not write the server list"))?;
        if bytes_contain_token_marker(&bytes) {
            return Err(CoreError::msg("refusing to write the server list"));
        }
        let temp = self.path.with_extension("json.tmp");
        {
            let mut options = OpenOptions::new();
            options.create(true).write(true).truncate(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let mut file = options
                .open(&temp)
                .map_err(|_| CoreError::msg("could not write the server list"))?;
            file.write_all(&bytes)
                .map_err(|_| CoreError::msg("could not write the server list"))?;
            file.sync_all().ok();
        }
        fs::rename(&temp, &self.path)
            .map_err(|_| CoreError::msg("could not write the server list"))?;
        Ok(())
    }
}

pub fn clean_name(name: &str) -> Result<String, CoreError> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > 80 {
        return Err(CoreError::msg("enter a display name up to 80 characters"));
    }
    if trimmed.chars().any(|ch| ch.is_control()) {
        return Err(CoreError::msg(
            "the display name cannot contain control characters",
        ));
    }
    Ok(trimmed.to_string())
}

fn bytes_contain_token_marker(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return true;
    };
    let lower = text.to_ascii_lowercase();
    ["refresh_token", "access_token", "id_token", "code_verifier"]
        .iter()
        .any(|marker| lower.contains(marker))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::url_policy::parse_server_url;

    #[test]
    fn round_trip_has_no_token_fields() {
        let dir = std::env::temp_dir().join(format!("aa-desktop-profiles-{}", Uuid::new_v4()));
        let mut store = ProfileStore::load(&dir).unwrap();
        let origin = parse_server_url("https://auth.example.com", false).unwrap();
        let profile = store.insert("Example", origin).unwrap();
        store.select(profile.id).unwrap();
        let raw = std::fs::read_to_string(dir.join("servers.json")).unwrap();
        assert!(raw.contains("https://auth.example.com"));
        assert!(!raw.to_ascii_lowercase().contains("token"));
        assert!(!raw.contains("code_verifier"));
        let loaded = ProfileStore::load(&dir).unwrap();
        assert_eq!(loaded.active().unwrap().id, profile.id);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
