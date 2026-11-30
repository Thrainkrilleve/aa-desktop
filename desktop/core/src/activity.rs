//! Recent ship and pod kills for the map overlay.
//!
//! One public ESI list covers every system. The webview never calls ESI or
//! zKillboard. A failure keeps the previous counts and says why, so a rate
//! limit does not wipe the layer.

use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

pub const SYSTEM_KILLS_URL: &str =
    "https://esi.evetech.net/latest/universe/system_kills/?datasource=tranquility";
pub const SYSTEM_JUMPS_URL: &str =
    "https://esi.evetech.net/latest/universe/system_jumps/?datasource=tranquility";
pub const SOVEREIGNTY_URL: &str =
    "https://esi.evetech.net/latest/sovereignty/map/?datasource=tranquility";
pub const ACTIVITY_USER_AGENT: &str =
    "aa-desktop/0.8.0 (intel-map; +https://github.com/Thrainkrilleve/aa-desktop)";
const TTL: Duration = Duration::from_secs(10 * 60);
const SOV_TTL: Duration = Duration::from_secs(30 * 60);
const BODY_LIMIT: usize = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KillCount {
    pub system_id: u32,
    pub ships: u32,
    pub pods: u32,
    pub npc: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JumpCount {
    pub system_id: u32,
    pub jumps: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SovSystem {
    pub system_id: u32,
    pub holder_id: i64,
    pub hue: u16,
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
        let npc = row.npc_kills.unwrap_or(0);
        if ships == 0 && pods == 0 && npc == 0 {
            continue;
        }
        counts.push(KillCount {
            system_id: row.system_id,
            ships,
            pods,
            npc,
        });
    }
    Ok(counts)
}

pub fn zkill_system_url(system_id: u32) -> String {
    format!("https://zkillboard.com/system/{system_id}/")
}

/// Public DOTLAN system page. The name has to be a plain system name.
pub fn dotlan_system_url(name: &str) -> Option<String> {
    if name.is_empty() || name.len() > 64 {
        return None;
    }
    if !name
        .chars()
        .all(|glyph| glyph.is_ascii_alphanumeric() || glyph == ' ' || glyph == '-' || glyph == '\'')
    {
        return None;
    }
    Some(format!(
        "https://evemaps.dotlan.net/system/{}",
        name.replace(' ', "_")
    ))
}

pub fn sov_hue(holder_id: i64) -> u16 {
    let mixed = (holder_id as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    ((mixed >> 48) % 360) as u16
}

pub fn parse_system_jumps(body: &[u8]) -> Result<Vec<JumpCount>, String> {
    if body.len() > BODY_LIMIT {
        return Err("jump list is too large".into());
    }
    let rows: Vec<EsiJump> =
        serde_json::from_slice(body).map_err(|_| "jump list could not be read".to_string())?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let jumps = row.ship_jumps.unwrap_or(0);
            if jumps == 0 {
                None
            } else {
                Some(JumpCount {
                    system_id: row.system_id,
                    jumps,
                })
            }
        })
        .collect())
}

pub fn parse_sovereignty(body: &[u8]) -> Result<Vec<SovSystem>, String> {
    if body.len() > BODY_LIMIT {
        return Err("sovereignty list is too large".into());
    }
    let rows: Vec<EsiSov> = serde_json::from_slice(body)
        .map_err(|_| "sovereignty list could not be read".to_string())?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let holder = row.alliance_id.or(row.faction_id)?;
            Some(SovSystem {
                system_id: row.system_id,
                holder_id: holder,
                hue: sov_hue(holder),
            })
        })
        .collect())
}

pub fn interpret_jumps(
    status: u16,
    body: &[u8],
    previous: &[JumpCount],
) -> (Vec<JumpCount>, Option<String>) {
    interpret_layer(status, body, previous, parse_system_jumps, "jumps")
}

pub fn interpret_sovereignty(
    status: u16,
    body: &[u8],
    previous: &[SovSystem],
) -> (Vec<SovSystem>, Option<String>) {
    interpret_layer(status, body, previous, parse_sovereignty, "sovereignty")
}

fn interpret_layer<T: Clone>(
    status: u16,
    body: &[u8],
    previous: &[T],
    parse: fn(&[u8]) -> Result<Vec<T>, String>,
    name: &str,
) -> (Vec<T>, Option<String>) {
    if status == 429 || status == 420 {
        return (
            previous.to_vec(),
            Some(format!(
                "{name} {}",
                if previous.is_empty() {
                    "is rate limited"
                } else {
                    "is rate limited; showing the last saved counts"
                }
            )),
        );
    }
    if !(200..300).contains(&status) {
        return (
            previous.to_vec(),
            Some(format!(
                "{name} {}",
                if previous.is_empty() {
                    "is offline"
                } else {
                    "is offline; showing the last saved counts"
                }
            )),
        );
    }
    match parse(body) {
        Ok(rows) => (rows, None),
        Err(_) => (
            previous.to_vec(),
            Some(format!(
                "{name} {}",
                if previous.is_empty() {
                    "is offline"
                } else {
                    "is offline; showing the last saved counts"
                }
            )),
        ),
    }
}

pub struct JumpCache {
    fetched: Option<Instant>,
    rows: Vec<JumpCount>,
}

impl JumpCache {
    pub fn new() -> Self {
        Self {
            fetched: None,
            rows: Vec::new(),
        }
    }

    pub fn fresh(&self, now: Instant) -> bool {
        self.fetched
            .is_some_and(|fetched| now.saturating_duration_since(fetched) < TTL)
    }

    pub fn rows(&self) -> Vec<JumpCount> {
        self.rows.clone()
    }

    pub fn store(&mut self, rows: Vec<JumpCount>, now: Instant) {
        self.rows = rows;
        self.fetched = Some(now);
    }
}

impl Default for JumpCache {
    fn default() -> Self {
        Self::new()
    }
}

pub struct SovCache {
    fetched: Option<Instant>,
    rows: Vec<SovSystem>,
}

impl SovCache {
    pub fn new() -> Self {
        Self {
            fetched: None,
            rows: Vec::new(),
        }
    }

    pub fn fresh(&self, now: Instant) -> bool {
        self.fetched
            .is_some_and(|fetched| now.saturating_duration_since(fetched) < SOV_TTL)
    }

    pub fn rows(&self) -> Vec<SovSystem> {
        self.rows.clone()
    }

    pub fn store(&mut self, rows: Vec<SovSystem>, now: Instant) {
        self.rows = rows;
        self.fetched = Some(now);
    }
}

impl Default for SovCache {
    fn default() -> Self {
        Self::new()
    }
}

pub async fn fetch_system_kills() -> Result<Vec<u8>, u16> {
    fetch_esi(SYSTEM_KILLS_URL).await
}

pub async fn fetch_system_jumps() -> Result<Vec<u8>, u16> {
    fetch_esi(SYSTEM_JUMPS_URL).await
}

pub async fn fetch_sovereignty() -> Result<Vec<u8>, u16> {
    fetch_esi(SOVEREIGNTY_URL).await
}

async fn fetch_esi(url: &str) -> Result<Vec<u8>, u16> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(ACTIVITY_USER_AGENT)
        .build()
        .map_err(|_| 0u16)?;
    let response = client.get(url).send().await.map_err(|_| 0u16)?;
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
    npc_kills: Option<u32>,
}

#[derive(Deserialize)]
struct EsiJump {
    system_id: u32,
    ship_jumps: Option<u32>,
}

#[derive(Deserialize)]
struct EsiSov {
    system_id: u32,
    alliance_id: Option<i64>,
    faction_id: Option<i64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn esi_counts_drop_empty_systems_and_a_limit_keeps_the_previous_list() {
        let body = br#"[{"system_id":30000142,"ship_kills":2,"pod_kills":1,"npc_kills":9},{"system_id":30000144,"ship_kills":0,"pod_kills":0,"npc_kills":0}]"#;
        let counts = parse_system_kills(body).unwrap();
        assert_eq!(counts.len(), 1);
        assert_eq!(counts[0].system_id, 30000142);
        assert_eq!(counts[0].ships, 2);
        assert_eq!(counts[0].pods, 1);
        assert_eq!(counts[0].npc, 9);
        let npc_only =
            parse_system_kills(br#"[{"system_id":1,"ship_kills":0,"pod_kills":0,"npc_kills":3}]"#)
                .unwrap();
        assert_eq!(npc_only.len(), 1);
        assert_eq!(npc_only[0].npc, 3);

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
        assert_eq!(
            dotlan_system_url("New Caldari").as_deref(),
            Some("https://evemaps.dotlan.net/system/New_Caldari")
        );
        assert!(dotlan_system_url("https://evil.example").is_none());
    }

    #[test]
    fn jumps_and_sovereignty_keep_the_previous_list_when_limited() {
        let jumps = parse_system_jumps(
            br#"[{"system_id":30000142,"ship_jumps":12},{"system_id":30000144,"ship_jumps":0}]"#,
        )
        .unwrap();
        assert_eq!(jumps.len(), 1);
        assert_eq!(jumps[0].jumps, 12);
        let (kept, error) = interpret_jumps(429, b"", &jumps);
        assert_eq!(kept, jumps);
        assert!(error.unwrap().contains("rate limited"));

        let sov = parse_sovereignty(
            br#"[{"system_id":30000142,"alliance_id":99000001,"faction_id":null},{"system_id":30000700,"faction_id":500001}]"#,
        )
        .unwrap();
        assert_eq!(sov.len(), 2);
        assert_eq!(sov_hue(99000001), sov[0].hue);
        assert_ne!(sov_hue(99000001), sov_hue(500001));
        let now = Instant::now();
        let mut jumps_cache = JumpCache::new();
        jumps_cache.store(jumps.clone(), now);
        assert!(jumps_cache.fresh(now));
        assert!(!jumps_cache.fresh(now + Duration::from_secs(11 * 60)));
        let mut sov_cache = SovCache::new();
        sov_cache.store(sov.clone(), now);
        assert!(sov_cache.fresh(now + Duration::from_secs(29 * 60)));
        assert!(!sov_cache.fresh(now + Duration::from_secs(31 * 60)));
        let (kept_sov, _) = interpret_sovereignty(503, b"", &sov);
        assert_eq!(kept_sov, sov);
    }
}
