//! DOTLAN-style region schematic.
//!
//! Systems in one region sit on a grid so the cards cannot share a cell.
//! A gate that leaves the region becomes a stub for that neighbor. The same
//! region always lays out the same way.

use crate::new_eden::Map;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchematicCard {
    pub id: u32,
    pub name: String,
    pub region: String,
    pub security: f32,
    pub col: u16,
    pub row: u16,
    pub stub: bool,
    pub exit_region: String,
    pub station: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchematicLink {
    pub from_id: u32,
    pub to_id: u32,
    pub bridge: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schematic {
    pub region: String,
    pub cards: Vec<SchematicCard>,
    pub links: Vec<SchematicLink>,
}

pub fn layout_region(map: &Map, region: &str, bridges: &[(u32, u32)]) -> Schematic {
    let mut inside: Vec<usize> = map
        .systems()
        .iter()
        .enumerate()
        .filter(|(_, system)| system.region == region)
        .map(|(index, _)| index)
        .collect();
    inside.sort_by(|&left, &right| {
        let a = &map.systems()[left];
        let b = &map.systems()[right];
        b.y.total_cmp(&a.y)
            .then(a.x.total_cmp(&b.x))
            .then(a.id.cmp(&b.id))
    });
    let columns = ((inside.len() as f32).sqrt().ceil() as usize).max(1);
    let mut cards = Vec::new();
    for (order, index) in inside.iter().copied().enumerate() {
        let system = &map.systems()[index];
        cards.push(SchematicCard {
            id: system.id,
            name: system.name.clone(),
            region: system.region.clone(),
            security: system.security,
            col: (order % columns) as u16,
            row: (order / columns) as u16,
            stub: false,
            exit_region: String::new(),
            station: system.station,
        });
    }
    let mut links = Vec::new();
    let mut seen_links: BTreeSet<(u32, u32, bool)> = BTreeSet::new();
    let mut stubs: BTreeMap<u32, usize> = BTreeMap::new();
    let push_link = |links: &mut Vec<SchematicLink>,
                     seen: &mut BTreeSet<(u32, u32, bool)>,
                     from: u32,
                     to: u32,
                     bridge: bool| {
        let key = if from < to {
            (from, to, bridge)
        } else {
            (to, from, bridge)
        };
        if seen.insert(key) {
            links.push(SchematicLink {
                from_id: from,
                to_id: to,
                bridge,
            });
        }
    };
    for index in &inside {
        let system = &map.systems()[*index];
        for neighbor in map.gates(*index) {
            let other = &map.systems()[*neighbor as usize];
            if other.region == region {
                push_link(&mut links, &mut seen_links, system.id, other.id, false);
                continue;
            }
            stubs.entry(other.id).or_insert(*neighbor as usize);
            push_link(&mut links, &mut seen_links, system.id, other.id, false);
        }
    }
    for (from_id, to_id) in bridges {
        let Some(from_slot) = map.slot(*from_id) else {
            continue;
        };
        let Some(to_slot) = map.slot(*to_id) else {
            continue;
        };
        let from = &map.systems()[from_slot];
        let to = &map.systems()[to_slot];
        let from_in = from.region == region;
        let to_in = to.region == region;
        if from_in && to_in {
            push_link(&mut links, &mut seen_links, from.id, to.id, true);
        } else if from_in {
            stubs.entry(to.id).or_insert(to_slot);
            push_link(&mut links, &mut seen_links, from.id, to.id, true);
        } else if to_in {
            stubs.entry(from.id).or_insert(from_slot);
            push_link(&mut links, &mut seen_links, to.id, from.id, true);
        }
    }
    let mut stub_ids: Vec<u32> = stubs.keys().copied().collect();
    stub_ids.sort_by(|left, right| {
        let a = &map.systems()[stubs[left]];
        let b = &map.systems()[stubs[right]];
        a.region
            .cmp(&b.region)
            .then(a.name.cmp(&b.name))
            .then(a.id.cmp(&b.id))
    });
    let used = cards.len();
    for (order, id) in stub_ids.into_iter().enumerate() {
        let system = &map.systems()[stubs[&id]];
        let cell = used + order;
        cards.push(SchematicCard {
            id: system.id,
            name: system.name.clone(),
            region: system.region.clone(),
            security: system.security,
            col: (cell % columns) as u16,
            row: (cell / columns) as u16,
            stub: true,
            exit_region: system.region.clone(),
            station: system.station,
        });
    }
    Schematic {
        region: region.to_string(),
        cards,
        links,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forge_layout_is_stable_and_cards_do_not_share_a_cell() {
        let map = Map::load();
        let first = layout_region(map, "The Forge", &[]);
        let second = layout_region(map, "The Forge", &[]);
        assert_eq!(first, second);
        assert!(first
            .cards
            .iter()
            .any(|card| card.name == "Jita" && !card.stub));
        assert!(first.cards.iter().any(|card| card.stub));
        let mut cells = BTreeSet::new();
        for card in &first.cards {
            assert!(
                cells.insert((card.col, card.row)),
                "two cards on {} {}",
                card.col,
                card.row
            );
        }
        assert!(layout_region(map, "Not A Region", &[]).cards.is_empty());
    }
}
