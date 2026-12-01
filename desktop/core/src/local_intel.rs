//! Public ESI lookups for a pasted local list.
//!
//! `/universe/ids/`, `/characters/affiliation/`, and `/universe/names/`
//! need no token. A rate limit or a bad body returns the names we already
//! have and says the lookup is limited. zKill links are built here so the
//! window cannot pass an arbitrary address.

use crate::CoreError;
use serde::Serialize;

pub const IDS_URL: &str = "https://esi.evetech.net/latest/universe/ids/?datasource=tranquility";
pub const AFFILIATION_URL: &str =
    "https://esi.evetech.net/latest/characters/affiliation/?datasource=tranquility";
pub const NAMES_URL: &str = "https://esi.evetech.net/latest/universe/names/?datasource=tranquility";
pub const LOCAL_USER_AGENT: &str =
    "aa-desktop/0.8.1 (local-scan; +https://github.com/Thrainkrilleve/aa-desktop)";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PilotAffiliation {
    pub name: String,
    pub character_id: Option<i64>,
    pub corporation_id: Option<i64>,
    pub corporation: Option<String>,
    pub alliance_id: Option<i64>,
    pub alliance: Option<String>,
    pub hostile: bool,
}

pub fn zkill_entity_url(kind: &str, id: i64) -> Option<String> {
    if id <= 0 {
        return None;
    }
    let path = match kind {
        "character" => "character",
        "corporation" => "corporation",
        "alliance" => "alliance",
        _ => return None,
    };
    Some(format!("https://zkillboard.com/{path}/{id}/"))
}

pub fn interpret_ids(body: &[u8]) -> Result<Vec<(String, i64)>, CoreError> {
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|_| CoreError::msg("character lookup could not be read"))?;
    let Some(rows) = value.get("characters").and_then(|item| item.as_array()) else {
        return Ok(Vec::new());
    };
    let mut found = Vec::new();
    for row in rows {
        let Some(name) = row.get("name").and_then(|item| item.as_str()) else {
            continue;
        };
        let Some(id) = row.get("id").and_then(|item| item.as_i64()) else {
            continue;
        };
        if id > 0 && !name.trim().is_empty() {
            found.push((name.trim().to_string(), id));
        }
    }
    Ok(found)
}

pub fn interpret_affiliation(body: &[u8]) -> Result<Vec<(i64, i64, Option<i64>)>, CoreError> {
    let rows: Vec<serde_json::Value> = serde_json::from_slice(body)
        .map_err(|_| CoreError::msg("affiliation could not be read"))?;
    let mut found = Vec::new();
    for row in rows {
        let Some(character) = row.get("character_id").and_then(|item| item.as_i64()) else {
            continue;
        };
        let Some(corporation) = row.get("corporation_id").and_then(|item| item.as_i64()) else {
            continue;
        };
        let alliance = row.get("alliance_id").and_then(|item| item.as_i64());
        found.push((character, corporation, alliance));
    }
    Ok(found)
}

pub fn interpret_names(body: &[u8]) -> Result<Vec<(i64, String)>, CoreError> {
    let rows: Vec<serde_json::Value> =
        serde_json::from_slice(body).map_err(|_| CoreError::msg("names could not be read"))?;
    let mut found = Vec::new();
    for row in rows {
        let Some(id) = row.get("id").and_then(|item| item.as_i64()) else {
            continue;
        };
        let Some(name) = row.get("name").and_then(|item| item.as_str()) else {
            continue;
        };
        if id > 0 && !name.trim().is_empty() {
            found.push((id, name.trim().to_string()));
        }
    }
    Ok(found)
}

pub fn assemble_pilots(
    names: &[String],
    ids: &[(String, i64)],
    affiliation: &[(i64, i64, Option<i64>)],
    resolved: &[(i64, String)],
    hostile_terms: &[String],
) -> Vec<PilotAffiliation> {
    names
        .iter()
        .map(|name| {
            let character_id = ids
                .iter()
                .find(|(found, _)| found.eq_ignore_ascii_case(name))
                .map(|(_, id)| *id);
            let (corporation_id, alliance_id) = character_id
                .and_then(|id| {
                    affiliation
                        .iter()
                        .find(|(character, _, _)| *character == id)
                        .map(|(_, corporation, alliance)| (Some(*corporation), *alliance))
                })
                .unwrap_or((None, None));
            let corporation = corporation_id.and_then(|id| name_of(resolved, id));
            let alliance = alliance_id.and_then(|id| name_of(resolved, id));
            let labels = [corporation.as_deref(), alliance.as_deref()];
            let hostile = labels
                .into_iter()
                .flatten()
                .any(|label| hostile_terms.iter().any(|term| mentions(term, label)));
            PilotAffiliation {
                name: name.clone(),
                character_id,
                corporation_id,
                corporation,
                alliance_id,
                alliance,
                hostile,
            }
        })
        .collect()
}

fn mentions(term: &str, label: &str) -> bool {
    if label.chars().count() < 3 || term.trim().is_empty() {
        return false;
    }
    let term = term.to_ascii_lowercase();
    let label = label.to_ascii_lowercase();
    term.contains(&label)
}

fn name_of(resolved: &[(i64, String)], id: i64) -> Option<String> {
    resolved
        .iter()
        .find(|(found, _)| *found == id)
        .map(|(_, name)| name.clone())
}

pub async fn post_public(url: &str, body: &serde_json::Value) -> Result<Vec<u8>, u16> {
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(std::time::Duration::from_secs(5))
        .timeout(std::time::Duration::from_secs(12))
        .user_agent(LOCAL_USER_AGENT)
        .build()
        .map_err(|_| 0u16)?;
    let response = client.post(url).json(body).send().await.map_err(|_| 0u16)?;
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        return Err(status);
    }
    let bytes = response.bytes().await.map_err(|_| 0u16)?;
    if bytes.len() > 1024 * 1024 {
        return Err(0);
    }
    Ok(bytes.to_vec())
}

pub fn limited_message(status: u16) -> Option<&'static str> {
    if status == 420 || status == 429 {
        Some("ESI is rate limited. Names are shown without corporation until the next try.")
    } else if !(200..300).contains(&status) && status != 0 {
        Some("ESI did not answer. Names are shown without corporation.")
    } else if status == 0 {
        Some("ESI is offline. Names are shown without corporation.")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_affiliation_and_names_group_a_pilot_and_mark_a_known_hostile() {
        let ids = interpret_ids(
            br#"{"characters":[{"id":100,"name":"Example Pilot"}],"corporations":[]}"#,
        )
        .unwrap();
        let affiliation = interpret_affiliation(
            br#"[{"character_id":100,"corporation_id":200,"alliance_id":300}]"#,
        )
        .unwrap();
        let names = interpret_names(
            br#"[{"id":200,"name":"Example Corp","category":"corporation"},{"id":300,"name":"Example Alliance","category":"alliance"}]"#,
        )
        .unwrap();
        let pilots = assemble_pilots(
            &["Example Pilot".to_string(), "Unknown Pilot".to_string()],
            &ids,
            &affiliation,
            &names,
            &["Example Alliance".to_string()],
        );
        assert_eq!(pilots[0].character_id, Some(100));
        assert_eq!(pilots[0].corporation.as_deref(), Some("Example Corp"));
        assert_eq!(pilots[0].alliance.as_deref(), Some("Example Alliance"));
        assert!(pilots[0].hostile);
        assert!(pilots[1].character_id.is_none());
        assert!(!pilots[1].hostile);
        assert_eq!(
            zkill_entity_url("character", 100).as_deref(),
            Some("https://zkillboard.com/character/100/")
        );
        assert!(zkill_entity_url("system", 100).is_none());
        assert!(zkill_entity_url("character", 0).is_none());
        assert!(limited_message(429).unwrap().contains("rate limited"));
    }
}
