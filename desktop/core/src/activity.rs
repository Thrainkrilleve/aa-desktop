//! Recent ship and pod kills for the map overlay.
//!
//! One public ESI list covers every system. The webview never calls ESI or
//! zKillboard. A failure keeps the previous counts and says why, so a rate
//! limit does not wipe the layer.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const SYSTEM_KILLS_URL: &str =
    "https://esi.evetech.net/latest/universe/system_kills/?datasource=tranquility";
pub const ACTIVITY_USER_AGENT: &str =
    "aa-desktop/0.6.0 (intel-map; +https://github.com/Thrainkrilleve/aa-desktop)";
const TTL: Duration = Duration::from_secs(10 * 60);
const BODY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillCount {
    pub system_id: u32,
    pub ships: u32,
    pub pods: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityView {
    pub counts: Vec<KillCount>,
    pub error: Option<String>,
}

pub struct ActivityCache {
    fetched: Option<Instant>,
    counts: Vec<KillCount>,
}

impl ActivityCache {
    pub fn new() -> Self {
        Self {
            fetched: None,
            counts: Vec::new(),
        }
    }

    pub fn fresh(&self, now: Instant) -> bool {
        self.fetched
            .is_some_and(|fetched| now.saturating_duration_since(fetched) < TTL)
    }

    pub fn view(&self) -> ActivityView {
        ActivityView {
            counts: self.counts.clone(),
            error: None,
        }
    }

    pub fn store(&mut self, counts: Vec<KillCount>, now: Instant) {
        self.counts = counts;
        self.fetched = Some(now);
    }
}

impl Default for ActivityCache {
    fn default() -> Self {
        Self::new()
    }
}

pub fn interpret_kills(status: u16, body: &[u8], previous: &[KillCount]) -> ActivityView {
    if status == 429 || status == 420 {
        return ActivityView {
            counts: previous.to_vec(),
            error: Some(limited_message(previous)),
        };
    }
    if !(200..300).contains(&status) {
        return ActivityView {
            counts: previous.to_vec(),
            error: Some(offline_message(previous)),
        };
    }
    match parse_system_kills(body) {
        Ok(counts) => ActivityView {
            counts,
            error: None,
        },
        Err(_) => ActivityView {
            counts: previous.to_vec(),
            error: Some(offline_message(previous)),
        },
    }
}

pub fn parse_system_kills(body: &[u8]) -> Result<Vec<KillCount>, String> {
    if body.len() > BODY_LIMIT {
        return Err("activity list is too large".into());
    }
    let rows: Vec<EsiKill> =
        serde_json::from_slice(body).map_err(|_| "activity list could not be read".to_string())?;
    let mut counts = Vec::new();
    for row in rows {
        let ships = row.ship_kills.unwrap_or(0);
        let pods = row.pod_kills.unwrap_or(0);
        if ships == 0 && pods == 0 {
            continue;
        }
        counts.push(KillCount {
            system_id: row.system_id,
            ships,
            pods,
        });
    }
    Ok(counts)
}

pub fn zkill_system_url(system_id: u32) -> String {
    format!("https://zkillboard.com/system/{system_id}/")
}

pub async fn fetch_system_kills() -> Result<Vec<u8>, u16> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(ACTIVITY_USER_AGENT)
        .build()
        .map_err(|_| 0u16)?;
    let response = client
        .get(SYSTEM_KILLS_URL)
        .send()
        .await
        .map_err(|_| 0u16)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(status);
    }
    let bytes = response.bytes().await.map_err(|_| 0u16)?;
    if bytes.len() > BODY_LIMIT {
        return Err(0);
    }
    Ok(bytes.to_vec())
}

fn limited_message(previous: &[KillCount]) -> String {
    if previous.is_empty() {
        "activity is rate limited".to_string()
    } else {
        "activity is rate limited; showing the last saved counts".to_string()
    }
}

fn offline_message(previous: &[KillCount]) -> String {
    if previous.is_empty() {
        "activity is offline".to_string()
    } else {
        "activity is offline; showing the last saved counts".to_string()
    }
}

#[derive(Deserialize)]
struct EsiKill {
    system_id: u32,
    ship_kills: Option<u32>,
    pod_kills: Option<u32>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esi_counts_drop_empty_systems_and_a_limit_keeps_the_previous_list() {
        let body = br#"[{"system_id":30000142,"ship_kills":2,"pod_kills":1,"npc_kills":9},{"system_id":30000144,"ship_kills":0,"pod_kills":0,"npc_kills":4}]"#;
        let counts = parse_system_kills(body).unwrap();
        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].system_id, 30000142);
        assert_eq!(counts[0].ships, 2);
        assert_eq!(counts[0].pods, 1);

        let kept = interpret_kills(429, b"", &counts);
        assert_eq!(kept.counts, counts);
        assert!(kept.error.unwrap().contains("rate limited"));

        let offline = interpret_kills(200, b"not-json", &[]);
        assert!(offline.counts.is_empty());
        assert_eq!(offline.error.as_deref(), Some("activity is offline"));
    }

    #[test]
    fn the_zkill_link_is_only_the_public_system_page() {
        assert_eq!(
            zkill_system_url(30000142),
            "https://zkillboard.com/system/30000142/"
        );
        assert!(!zkill_system_url(30000142).contains("token"));
        assert_eq!(
            SYSTEM_KILLS_URL,
            "https://esi.evetech.net/latest/universe/system_kills/?datasource=tranquility"
        );
    }
}
