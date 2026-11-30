//! Jump-distance alerts.
//!
//! A report alerts when it is within the configured jumps of an online alt
//! or the pinned staging system. Clear reports do not alert unless the line
//! also names a capital or a cyno and that switch is on.

use crate::intel_parse::IntelHit;
use crate::new_eden::Map;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AlertRules {
    pub max_jumps: u8,
    pub pinned_system_id: Option<u32>,
    pub capitals: bool,
    pub cyno: bool,
    pub sound: bool,
    pub notify: bool,
    /// Intel channels the pilot has seen. New ones are watched, but silent
    /// until Alert is turned on. Gamelogs and Local are never channels.
    #[serde(default)]
    pub channels: Vec<ChannelWatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChannelWatch {
    pub name: String,
    pub watch: bool,
    pub alert: bool,
}

impl Default for AlertRules {
    fn default() -> Self {
        Self {
            max_jumps: 5,
            pinned_system_id: None,
            capitals: true,
            cyno: true,
            sound: true,
            notify: true,
            channels: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Alert {
    pub system_id: u32,
    pub system: String,
    pub jumps: u16,
    pub detail: String,
    pub sound: bool,
    pub notify: bool,
    pub test: bool,
    /// Built-in tone id, or `custom` for the file in app data.
    #[serde(default = "default_tone")]
    pub tone: String,
}

fn default_tone() -> String {
    "ping".to_string()
}

pub fn evaluate(map: &Map, alts: &[u32], rules: &AlertRules, hit: &IntelHit) -> Option<Alert> {
    let keyword = (rules.capitals && hit.capital) || (rules.cyno && hit.cyno);
    if hit.clear && !keyword {
        return None;
    }
    if hit.count == 0 && !keyword && !hit.gatecamp {
        return None;
    }
    let jumps = map.jumps_from(
        alts.iter().copied().chain(rules.pinned_system_id),
        hit.system_id,
    )?;
    if jumps > u16::from(rules.max_jumps) {
        return None;
    }
    Some(Alert {
        system_id: hit.system_id,
        system: hit.system.clone(),
        jumps,
        detail: hit.detail.clone(),
        sound: rules.sound,
        notify: rules.notify,
        test: false,
        tone: if hit.capital || hit.cyno {
            "capital".to_string()
        } else {
            "hostile".to_string()
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::intel_parse::parse_intel;

    #[test]
    fn a_hostile_inside_the_radius_alerts_and_a_clear_does_not() {
        let map = Map::load();
        let jita = map.get_name("Jita").unwrap().id;
        let rules = AlertRules {
            max_jumps: 2,
            pinned_system_id: Some(jita),
            ..AlertRules::default()
        };
        let near = &parse_intel(map, "5 in Perimeter")[0];
        let alert = evaluate(map, &[], &rules, near).unwrap();
        assert_eq!(alert.jumps, 1);
        assert!(alert.sound);

        let clear = &parse_intel(map, "Perimeter clr")[0];
        assert!(evaluate(map, &[], &rules, clear).is_none());

        let far = &parse_intel(map, "8 in Amarr")[0];
        assert!(evaluate(map, &[], &rules, far).is_none());

        let cyno = &parse_intel(map, "cyno Perimeter")[0];
        assert!(evaluate(map, &[jita], &rules, cyno).is_some());
    }
}
