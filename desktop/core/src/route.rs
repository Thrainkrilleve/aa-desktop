//! Gate routes plus Ansiblex jump bridges.
//!
//! Shortest is a unit-cost search. Safer charges extra to enter low-sec,
//! null-sec, and Pochven, so a longer high-sec path can win. Avoid-hostile
//! keeps a path when every route is dirty, and marks those systems instead
//! of pretending the route does not exist. A bridge is one jump in every mode.

use crate::new_eden::Map;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RouteMode {
    Shortest,
    Safer,
    AvoidHostile,
}

impl RouteMode {
    pub fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "safer" | "highsec" | "high-sec" => Self::Safer,
            "avoid" | "avoid-hostile" | "hostile" => Self::AvoidHostile,
            _ => Self::Shortest,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnsiblexBridge {
    pub from_id: u32,
    pub to_id: u32,
    pub from_name: String,
    pub to_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteHop {
    pub system_id: u32,
    pub name: String,
    pub region: String,
    pub security: f32,
    pub bridge: bool,
    pub hostile: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RoutePlan {
    pub jumps: u16,
    pub hops: Vec<RouteHop>,
    pub error: Option<String>,
}

/// Lines copied from the game or a bridge list. A line is kept when both
/// sides name a known system and they are not the same system.
pub fn parse_bridges(map: &Map, text: &str) -> Vec<AnsiblexBridge> {
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((left, right)) = split_pair(line) else {
            continue;
        };
        let Some(from) = map.get_name(left.trim()) else {
            continue;
        };
        let Some(to) = map.get_name(right.trim()) else {
            continue;
        };
        if from.id == to.id {
            continue;
        }
        found.push(AnsiblexBridge {
            from_id: from.id,
            to_id: to.id,
            from_name: from.name.clone(),
            to_name: to.name.clone(),
        });
    }
    merge_bridges(&[], &found)
}

pub fn merge_bridges(existing: &[AnsiblexBridge], added: &[AnsiblexBridge]) -> Vec<AnsiblexBridge> {
    let mut out = existing.to_vec();
    for bridge in added {
        if bridge.from_id == bridge.to_id {
            continue;
        }
        let pair = pair_key(bridge.from_id, bridge.to_id);
        if out
            .iter()
            .any(|item| pair_key(item.from_id, item.to_id) == pair)
        {
            continue;
        }
        out.push(bridge.clone());
    }
    out
}

pub fn remove_bridge(existing: &[AnsiblexBridge], from_id: u32, to_id: u32) -> Vec<AnsiblexBridge> {
    let pair = pair_key(from_id, to_id);
    existing
        .iter()
        .filter(|item| pair_key(item.from_id, item.to_id) != pair)
        .cloned()
        .collect()
}

pub fn plan_route(
    map: &Map,
    origin: u32,
    destination: u32,
    mode: RouteMode,
    bridges: &[AnsiblexBridge],
    hostile: &[u32],
) -> RoutePlan {
    let Some(start) = map.slot(origin) else {
        return empty("the origin system is not on the map");
    };
    let Some(goal) = map.slot(destination) else {
        return empty("the destination system is not on the map");
    };
    let hostile: HashSet<u32> = hostile.iter().copied().collect();
    if start == goal {
        return RoutePlan {
            jumps: 0,
            hops: vec![hop(map, start, false, &hostile)],
            error: None,
        };
    }

    let mut extra: Vec<Vec<(u32, bool)>> = vec![Vec::new(); map.len()];
    for bridge in bridges {
        let Some(from) = map.slot(bridge.from_id) else {
            continue;
        };
        let Some(to) = map.slot(bridge.to_id) else {
            continue;
        };
        if from == to {
            continue;
        }
        extra[from].push((to as u32, true));
        extra[to].push((from as u32, true));
    }

    let mut best = vec![u32::MAX; map.len()];
    let mut parent: Vec<Option<(usize, bool)>> = vec![None; map.len()];
    let mut heap = BinaryHeap::new();
    best[start] = 0;
    heap.push(Reverse((0u32, start)));
    while let Some(Reverse((cost, node))) = heap.pop() {
        if cost != best[node] {
            continue;
        }
        if node == goal {
            break;
        }
        let mut steps: Vec<(u32, bool)> = map
            .gates(node)
            .iter()
            .copied()
            .map(|next| (next, false))
            .collect();
        steps.extend(extra[node].iter().copied());
        for (next, bridge) in steps {
            let next = next as usize;
            let step = enter_cost(map, next, mode, &hostile).max(1);
            let total = cost.saturating_add(step);
            if total < best[next] {
                best[next] = total;
                parent[next] = Some((node, bridge));
                heap.push(Reverse((total, next)));
            }
        }
    }
    if best[goal] == u32::MAX {
        return empty("no route");
    }

    let mut slots = vec![goal];
    // How each step after the origin was entered. The origin itself is not a jump.
    let mut arrived = Vec::new();
    let mut cursor = goal;
    while cursor != start {
        let Some((prev, via_bridge)) = parent[cursor] else {
            return empty("no route");
        };
        arrived.push(via_bridge);
        cursor = prev;
        slots.push(cursor);
        if slots.len() > map.len() {
            return empty("no route");
        }
    }
    slots.reverse();
    arrived.reverse();
    let hops: Vec<RouteHop> = slots
        .iter()
        .enumerate()
        .map(|(index, slot)| {
            let via_bridge = index > 0 && arrived[index - 1];
            hop(map, *slot, via_bridge, &hostile)
        })
        .collect();
    let jumps = (hops.len() - 1) as u16;
    RoutePlan {
        jumps,
        hops,
        error: None,
    }
}

fn hop(map: &Map, slot: usize, bridge: bool, hostile: &HashSet<u32>) -> RouteHop {
    let system = &map.systems()[slot];
    RouteHop {
        system_id: system.id,
        name: system.name.clone(),
        region: system.region.clone(),
        security: system.security,
        bridge,
        hostile: hostile.contains(&system.id),
    }
}

fn enter_cost(map: &Map, slot: usize, mode: RouteMode, hostile: &HashSet<u32>) -> u32 {
    let system = &map.systems()[slot];
    match mode {
        RouteMode::Shortest => 1,
        RouteMode::Safer => {
            if system.region == "Pochven" {
                30
            } else if system.security >= 0.45 {
                1
            } else if system.security > 0.0 {
                12
            } else {
                50
            }
        }
        RouteMode::AvoidHostile => {
            if hostile.contains(&system.id) {
                500
            } else {
                1
            }
        }
    }
}

fn empty(message: &str) -> RoutePlan {
    RoutePlan {
        jumps: 0,
        hops: Vec::new(),
        error: Some(message.to_string()),
    }
}

fn pair_key(left: u32, right: u32) -> (u32, u32) {
    if left < right {
        (left, right)
    } else {
        (right, left)
    }
}

fn split_pair(line: &str) -> Option<(&str, &str)> {
    const MARKS: &[&str] = &["»", "→", ">>", "->", "-->", ">"];
    for mark in MARKS {
        if let Some((left, right)) = line.split_once(mark) {
            if !left.trim().is_empty() && !right.trim().is_empty() {
                return Some((left, right));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bridge_text_keeps_real_pairs_and_drops_the_rest() {
        let map = Map::load();
        let bridges = parse_bridges(
            map,
            "Jita » Perimeter\nJita -> Amarr\nJita » Jita\nnot a route\n# comment\n",
        );
        assert_eq!(bridges.len(), 2);
        assert_eq!(bridges[0].from_name, "Jita");
        assert_eq!(bridges[0].to_name, "Perimeter");
        assert_eq!(bridges[1].to_name, "Amarr");
        let again = merge_bridges(&bridges, &bridges);
        assert_eq!(again.len(), 2);
    }

    #[test]
    fn shortest_jita_perimeter_is_one_jump_and_a_bridge_skips_the_long_way() {
        let map = Map::load();
        let jita = map.get_name("Jita").unwrap().id;
        let perimeter = map.get_name("Perimeter").unwrap().id;
        let amarr = map.get_name("Amarr").unwrap().id;
        let plain = plan_route(map, jita, perimeter, RouteMode::Shortest, &[], &[]);
        assert_eq!(plain.jumps, 1);
        assert!(plain.error.is_none());
        assert!(!plain.hops[1].bridge);

        let far = plan_route(map, jita, amarr, RouteMode::Shortest, &[], &[]);
        assert!(far.jumps > 5 && far.jumps < 40);

        let bridges = parse_bridges(map, "Jita » Amarr\n");
        let bridged = plan_route(map, jita, amarr, RouteMode::Shortest, &bridges, &[]);
        assert_eq!(bridged.jumps, 1);
        assert!(bridged.hops.last().unwrap().bridge);
        assert_eq!(bridged.hops.last().unwrap().name, "Amarr");
    }

    #[test]
    fn safer_does_not_add_lowsec_and_avoid_still_reaches_a_hostile_destination() {
        let map = Map::load();
        let jita = map.get_name("Jita").unwrap().id;
        let tama = map.get_name("Tama").unwrap().id;
        let shortest = plan_route(map, jita, tama, RouteMode::Shortest, &[], &[]);
        let safer = plan_route(map, jita, tama, RouteMode::Safer, &[], &[]);
        assert!(safer.error.is_none() && shortest.error.is_none());
        assert!(safer.jumps >= shortest.jumps);
        assert!(lowsec_hops(&safer) <= lowsec_hops(&shortest));

        let perimeter = map.get_name("Perimeter").unwrap().id;
        let avoided = plan_route(
            map,
            jita,
            perimeter,
            RouteMode::AvoidHostile,
            &[],
            &[perimeter],
        );
        assert_eq!(avoided.jumps, 1);
        assert!(avoided.hops.last().unwrap().hostile);
        let clear = plan_route(map, jita, perimeter, RouteMode::AvoidHostile, &[], &[]);
        assert_eq!(clear.jumps, shortest_jumps(map, jita, perimeter));
    }

    fn shortest_jumps(map: &Map, from: u32, to: u32) -> u16 {
        plan_route(map, from, to, RouteMode::Shortest, &[], &[]).jumps
    }

    fn lowsec_hops(plan: &RoutePlan) -> usize {
        plan.hops
            .iter()
            .filter(|hop| hop.region != "Pochven" && hop.security < 0.45)
            .count()
    }
}
