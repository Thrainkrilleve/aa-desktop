//! New Eden jump graph.
//!
//! The bundled table is k-space plus Pochven: system id, name, region,
//! constellation, security, a 2D map position, and stargate adjacency.
//! Jump counts are a breadth-first search over that table. Nothing here
//! calls the network.

use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MapPoint {
    pub id: u32,
    pub name: String,
    pub region: String,
    pub security: f32,
    pub x: f32,
    pub y: f32,
    /// EVE universe position in light-years. Jump range uses these, not the flat map.
    pub ly_x: f32,
    pub ly_y: f32,
    pub ly_z: f32,
    pub station: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct MapChart {
    pub systems: Vec<MapPoint>,
    pub links: Vec<[u32; 2]>,
}

const MAGIC: &[u8] = b"NED1";
const LY_MAGIC: &[u8] = b"LY01";
const TABLE: &[u8] = include_bytes!("../data/new_eden.bin");
/// Light-year positions for the same systems, in table order.
/// One light-year is 9,460,730,472,580,800 meters on the public star chart.
const LIGHT_YEARS: &[u8] = include_bytes!("../data/light_years.bin");

#[derive(Debug, Clone)]
pub struct System {
    pub id: u32,
    pub name: String,
    pub region: String,
    pub constellation: String,
    pub security: f32,
    pub x: f32,
    pub y: f32,
    pub ly_x: f32,
    pub ly_y: f32,
    pub ly_z: f32,
    pub station: bool,
    neighbors: Vec<u32>,
}

pub struct Map {
    systems: Vec<System>,
    by_id: HashMap<u32, u32>,
    by_name: HashMap<String, u32>,
    /// Longest name first, so "New Caldari" wins over a shorter name inside it.
    names_long_first: Vec<(String, u32)>,
}

impl Map {
    pub fn load() -> &'static Map {
        static MAP: OnceLock<Map> = OnceLock::new();
        MAP.get_or_init(|| {
            let mut map = Map::parse(TABLE).expect("bundled New Eden table");
            map.apply_light_years(LIGHT_YEARS)
                .expect("bundled light-year table");
            map
        })
    }

    pub fn parse(bytes: &[u8]) -> Result<Map, String> {
        if bytes.len() < 12 || &bytes[..4] != MAGIC {
            return Err("not a New Eden table".into());
        }
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        let edges = u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
        let mut cursor = 12;
        let mut systems = Vec::with_capacity(count);
        let mut by_id = HashMap::with_capacity(count);
        for index in 0..count {
            let id = read_u32(bytes, &mut cursor)?;
            let security = read_f32(bytes, &mut cursor)?;
            let _pad = read_f32(bytes, &mut cursor)?;
            let x = read_f32(bytes, &mut cursor)?;
            let y = read_f32(bytes, &mut cursor)?;
            let name = read_text(bytes, &mut cursor)?;
            let region = read_text(bytes, &mut cursor)?;
            let constellation = read_text(bytes, &mut cursor)?;
            by_id.insert(id, index as u32);
            systems.push(System {
                id,
                name,
                region,
                constellation,
                security,
                x,
                y,
                ly_x: 0.0,
                ly_y: 0.0,
                ly_z: 0.0,
                station: false,
                neighbors: Vec::new(),
            });
        }
        for _ in 0..edges {
            let from = read_u32(bytes, &mut cursor)? as usize;
            let to = read_u32(bytes, &mut cursor)? as usize;
            if from >= systems.len() || to >= systems.len() || from == to {
                return Err("stargate points outside the table".into());
            }
            systems[from].neighbors.push(to as u32);
            systems[to].neighbors.push(from as u32);
        }
        if cursor != bytes.len() {
            return Err("New Eden table has trailing bytes".into());
        }
        let mut by_name = HashMap::with_capacity(count);
        let mut names_long_first = Vec::with_capacity(count);
        for (index, system) in systems.iter().enumerate() {
            let key = system.name.to_lowercase();
            by_name.insert(key.clone(), index as u32);
            names_long_first.push((key, index as u32));
        }
        names_long_first.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.0.cmp(&b.0)));
        Ok(Map {
            systems,
            by_id,
            by_name,
            names_long_first,
        })
    }

    fn apply_light_years(&mut self, bytes: &[u8]) -> Result<(), String> {
        if bytes.len() < 8 || &bytes[..4] != LY_MAGIC {
            return Err("not a light-year table".into());
        }
        let count = u32::from_le_bytes(bytes[4..8].try_into().unwrap()) as usize;
        if count != self.systems.len() {
            return Err("light-year table does not match the map".into());
        }
        let mut cursor = 8;
        for system in &mut self.systems {
            let id = read_u32(bytes, &mut cursor)?;
            if id != system.id {
                return Err("light-year table is out of order".into());
            }
            system.ly_x = read_f32(bytes, &mut cursor)?;
            system.ly_y = read_f32(bytes, &mut cursor)?;
            system.ly_z = read_f32(bytes, &mut cursor)?;
            let flags = read_u32(bytes, &mut cursor)?;
            system.station = flags & 1 == 1;
        }
        if cursor != bytes.len() {
            return Err("light-year table has trailing bytes".into());
        }
        Ok(())
    }

    pub fn len(&self) -> usize {
        self.systems.len()
    }

    pub fn systems(&self) -> &[System] {
        &self.systems
    }

    pub fn chart(&self) -> MapChart {
        let mut links = Vec::new();
        for (index, system) in self.systems.iter().enumerate() {
            for neighbor in &system.neighbors {
                if *neighbor > index as u32 {
                    links.push([system.id, self.systems[*neighbor as usize].id]);
                }
            }
        }
        MapChart {
            systems: self
                .systems
                .iter()
                .map(|system| MapPoint {
                    id: system.id,
                    name: system.name.clone(),
                    region: system.region.clone(),
                    security: system.security,
                    x: system.x,
                    y: system.y,
                    ly_x: system.ly_x,
                    ly_y: system.ly_y,
                    ly_z: system.ly_z,
                    station: system.station,
                })
                .collect(),
            links,
        }
    }

    pub fn get_id(&self, id: u32) -> Option<&System> {
        self.by_id
            .get(&id)
            .map(|index| &self.systems[*index as usize])
    }

    pub(crate) fn slot(&self, id: u32) -> Option<usize> {
        self.by_id.get(&id).copied().map(|index| index as usize)
    }

    /// Neighbor indexes in the bundled table. A route search uses these
    /// instead of copying the chart into the webview.
    pub(crate) fn gates(&self, slot: usize) -> &[u32] {
        &self.systems[slot].neighbors
    }

    pub fn get_name(&self, name: &str) -> Option<&System> {
        self.by_name
            .get(&name.to_lowercase())
            .map(|index| &self.systems[*index as usize])
    }

    /// Jump count, or `None` when the systems are not connected. Zero is the
    /// same system.
    pub fn jumps(&self, from: u32, to: u32) -> Option<u16> {
        let start = *self.by_id.get(&from)?;
        let goal = *self.by_id.get(&to)?;
        if start == goal {
            return Some(0);
        }
        self.nearest(std::iter::once(start), goal)
    }

    /// Fewest jumps from any of `from` to `to`.
    pub fn jumps_from(&self, from: impl IntoIterator<Item = u32>, to: u32) -> Option<u16> {
        let goal = *self.by_id.get(&to)?;
        let starts = from
            .into_iter()
            .filter_map(|id| self.by_id.get(&id).copied());
        self.nearest(starts, goal)
    }

    fn nearest(&self, starts: impl Iterator<Item = u32>, goal: u32) -> Option<u16> {
        let mut seen = vec![0u32; self.systems.len()];
        let mut queue = std::collections::VecDeque::new();
        let stamp = 1u32;
        for start in starts {
            if start == goal {
                return Some(0);
            }
            if seen[start as usize] == stamp {
                continue;
            }
            seen[start as usize] = stamp;
            queue.push_back((start, 0u16));
        }
        while let Some((index, depth)) = queue.pop_front() {
            for next in &self.systems[index as usize].neighbors {
                if seen[*next as usize] == stamp {
                    continue;
                }
                if *next == goal {
                    return Some(depth + 1);
                }
                seen[*next as usize] = stamp;
                queue.push_back((*next, depth + 1));
            }
        }
        None
    }

    /// System names mentioned in `text`, longest match first, without overlap.
    pub fn systems_in(&self, text: &str) -> Vec<&System> {
        let hay = text.to_lowercase();
        let bytes = hay.as_bytes();
        let mut taken: Vec<(usize, usize)> = Vec::new();
        let mut found = Vec::new();
        for (name, index) in &self.names_long_first {
            let mut from = 0;
            while let Some(pos) = hay[from..].find(name.as_str()) {
                let at = from + pos;
                let end = at + name.len();
                let before = at == 0 || !name_byte(bytes[at - 1]);
                let after = end == bytes.len() || !name_byte(bytes[end]);
                let overlaps = taken.iter().any(|(start, stop)| at < *stop && end > *start);
                if before && after && !overlaps {
                    taken.push((at, end));
                    found.push(&self.systems[*index as usize]);
                    break;
                }
                from = at + 1;
                if from >= hay.len() {
                    break;
                }
            }
        }
        found
    }
}

fn name_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric()
}

fn read_u32(bytes: &[u8], cursor: &mut usize) -> Result<u32, String> {
    let end = cursor.checked_add(4).ok_or("truncated table")?;
    let word = bytes
        .get(*cursor..end)
        .ok_or("truncated table")?
        .try_into()
        .unwrap();
    *cursor = end;
    Ok(u32::from_le_bytes(word))
}

fn read_f32(bytes: &[u8], cursor: &mut usize) -> Result<f32, String> {
    Ok(f32::from_le_bytes(read_u32(bytes, cursor)?.to_le_bytes()))
}

fn read_text(bytes: &[u8], cursor: &mut usize) -> Result<String, String> {
    let end = cursor.checked_add(2).ok_or("truncated table")?;
    let len = u16::from_le_bytes(
        bytes
            .get(*cursor..end)
            .ok_or("truncated table")?
            .try_into()
            .unwrap(),
    ) as usize;
    *cursor = end;
    let text_end = cursor.checked_add(len).ok_or("truncated table")?;
    let text = bytes.get(*cursor..text_end).ok_or("truncated table")?;
    *cursor = text_end;
    String::from_utf8(text.to_vec()).map_err(|_| "system name is not utf-8".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    #[test]
    fn the_bundled_table_covers_new_eden_and_answers_jumps_quickly() {
        let map = Map::load();
        assert!(
            map.len() > 5000,
            "k-space plus Pochven is several thousand systems"
        );
        let jita = map.get_name("Jita").unwrap();
        let perimeter = map.get_name("Perimeter").unwrap();
        assert_eq!(map.jumps(jita.id, jita.id), Some(0));
        assert_eq!(map.jumps(jita.id, perimeter.id), Some(1));
        let amarr = map.get_name("Amarr").unwrap();
        let across = map.jumps(jita.id, amarr.id).unwrap();
        assert!(across > 5 && across < 40, "Jita to Amarr was {across}");
        let pochven = map
            .systems()
            .iter()
            .find(|system| system.region == "Pochven")
            .unwrap();
        assert!(map.get_id(pochven.id).is_some());
        let started = Instant::now();
        for _ in 0..100 {
            assert!(map.jumps(jita.id, amarr.id).is_some());
        }
        assert!(
            started.elapsed().as_millis() < 100,
            "100 jump counts took {:?}",
            started.elapsed()
        );
    }

    #[test]
    fn system_names_match_as_whole_words_and_prefer_the_longer_name() {
        let map = Map::load();
        let found = map.systems_in("hostile 5 in Jita, clear in Perimeter");
        let names: Vec<&str> = found.iter().map(|system| system.name.as_str()).collect();
        assert!(names.contains(&"Jita"));
        assert!(names.contains(&"Perimeter"));
        assert!(map.systems_in("not-a-system-name").is_empty());
        assert!(
            map.systems_in("JitaExtra").is_empty(),
            "a longer token is not the system Jita"
        );
    }
}
