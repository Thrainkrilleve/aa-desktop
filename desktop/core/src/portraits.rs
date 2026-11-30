//! Real character portraits from the public CCP image server.
//!
//! The bytes are cached on disk. The webview never fetches them itself, and
//! this module does not invent a picture when the server has none.

use reqwest::redirect::Policy;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub fn portrait_url(character_id: i64) -> Option<String> {
    if character_id <= 0 {
        return None;
    }
    Some(format!(
        "https://images.evetech.net/characters/{character_id}/portrait?size=64"
    ))
}

pub fn cached_portrait(directory: &Path, character_id: i64) -> Option<Vec<u8>> {
    let path = cache_path(directory, character_id)?;
    let bytes = fs::read(&path).ok()?;
    is_image(&bytes).then_some(bytes)
}

pub fn store_portrait(directory: &Path, character_id: i64, bytes: &[u8]) -> Option<PathBuf> {
    if !is_image(bytes) {
        return None;
    }
    let path = cache_path(directory, character_id)?;
    fs::create_dir_all(path.parent()?).ok()?;
    fs::write(&path, bytes).ok()?;
    Some(path)
}

fn cache_path(directory: &Path, character_id: i64) -> Option<PathBuf> {
    if character_id <= 0 {
        return None;
    }
    Some(
        directory
            .join("portraits")
            .join(format!("{character_id}.img")),
    )
}

fn is_image(bytes: &[u8]) -> bool {
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// Cached portrait as a data URL, fetching the CCP image once when it is missing.
pub async fn portraits_data_url(directory: &Path, character_id: i64) -> Option<String> {
    if let Some(bytes) = cached_portrait(directory, character_id) {
        return Some(data_url(&bytes));
    }
    let url = portrait_url(character_id)?;
    let client = reqwest::Client::builder()
        .redirect(Policy::limited(2))
        .connect_timeout(Duration::from_secs(5))
        .timeout(Duration::from_secs(10))
        .user_agent("aa-desktop")
        .build()
        .ok()?;
    let response = client.get(&url).send().await.ok()?;
    if !response.status().is_success() {
        return None;
    }
    let bytes = response.bytes().await.ok()?;
    if bytes.len() > 256 * 1024 {
        return None;
    }
    store_portrait(directory, character_id, &bytes)?;
    Some(data_url(&bytes))
}

fn data_url(bytes: &[u8]) -> String {
    let kind = if bytes.starts_with(b"\x89PNG") {
        "png"
    } else {
        "jpeg"
    };
    let encoded = base64_std(bytes);
    format!("data:image/{kind};base64,{encoded}")
}

fn base64_std(bytes: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    let mut index = 0;
    while index + 3 <= bytes.len() {
        let word = ((bytes[index] as u32) << 16)
            | ((bytes[index + 1] as u32) << 8)
            | bytes[index + 2] as u32;
        out.push(TABLE[((word >> 18) & 63) as usize] as char);
        out.push(TABLE[((word >> 12) & 63) as usize] as char);
        out.push(TABLE[((word >> 6) & 63) as usize] as char);
        out.push(TABLE[(word & 63) as usize] as char);
        index += 3;
    }
    if index < bytes.len() {
        let remain = bytes.len() - index;
        let mut word = (bytes[index] as u32) << 16;
        if remain == 2 {
            word |= (bytes[index + 1] as u32) << 8;
        }
        out.push(TABLE[((word >> 18) & 63) as usize] as char);
        out.push(TABLE[((word >> 12) & 63) as usize] as char);
        if remain == 2 {
            out.push(TABLE[((word >> 6) & 63) as usize] as char);
            out.push('=');
        } else {
            out.push('=');
            out.push('=');
        }
    }
    out
}

/// ESI `/universe/ids/` answer: character name to id. Other categories are ignored.
pub fn character_ids(body: &[u8]) -> Vec<(String, i64)> {
    let value: serde_json::Value = serde_json::from_slice(body).unwrap_or(serde_json::Value::Null);
    let Some(rows) = value.get("characters").and_then(|item| item.as_array()) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let name = row.get("name")?.as_str()?.trim();
            let id = row.get("id")?.as_i64()?;
            if name.is_empty() || name.len() > 64 || id <= 0 {
                return None;
            }
            Some((name.to_string(), id))
        })
        .collect()
}

/// A location hint from ESI, used only when the local log has not named a system.
pub fn system_from_location(body: &[u8]) -> Option<u32> {
    let value: serde_json::Value = serde_json::from_slice(body).ok()?;
    let id = value.get("solar_system_id")?.as_u64()?;
    u32::try_from(id).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn portraits_are_the_ccp_image_and_only_real_bytes_are_cached() {
        assert_eq!(
            portrait_url(100).as_deref(),
            Some("https://images.evetech.net/characters/100/portrait?size=64")
        );
        assert!(portrait_url(0).is_none());
        let dir = std::env::temp_dir().join(format!("aa-portrait-{}", uuid_bit()));
        assert!(store_portrait(&dir, 100, b"not an image").is_none());
        let jpeg = [0xFF, 0xD8, 0xFF, 0x00, 0x11];
        assert!(store_portrait(&dir, 100, &jpeg).is_some());
        assert_eq!(cached_portrait(&dir, 100).unwrap(), jpeg);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn esi_ids_and_location_read_only_the_character_fields() {
        let body = br#"{"characters":[{"id":100,"name":"Example Pilot"}],"corporations":[{"id":9,"name":"Other"}]}"#;
        assert_eq!(
            character_ids(body),
            vec![("Example Pilot".to_string(), 100)]
        );
        assert_eq!(
            system_from_location(br#"{"solar_system_id":30000142}"#),
            Some(30000142)
        );
        assert!(system_from_location(br#"{"solar_system_name":"Jita"}"#).is_none());
    }

    fn uuid_bit() -> u64 {
        use std::time::{SystemTime, UNIX_EPOCH};
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(1)
    }
}
