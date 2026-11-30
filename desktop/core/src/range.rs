//! Capital jump range on the real star-chart coordinates.
//!
//! Distance is Euclidean light-years. A stargate being one jump away does not
//! mean the systems are within a titan or a jump freighter's range.

use crate::new_eden::Map;

pub fn ly_between(left: (f32, f32, f32), right: (f32, f32, f32)) -> f32 {
    let dx = f64::from(left.0) - f64::from(right.0);
    let dy = f64::from(left.1) - f64::from(right.1);
    let dz = f64::from(left.2) - f64::from(right.2);
    (dx * dx + dy * dy + dz * dz).sqrt() as f32
}

/// Systems whose light-year distance from `origin` is within `light_years`.
/// The origin itself is not included. Unknown ids yield an empty list.
pub fn systems_in_range(map: &Map, origin: u32, light_years: f32) -> Vec<u32> {
    if !(light_years > 0.0) || !light_years.is_finite() {
        return Vec::new();
    }
    let Some(from) = map.get_id(origin) else {
        return Vec::new();
    };
    let origin_at = (from.ly_x, from.ly_y, from.ly_z);
    let mut hits = Vec::new();
    for system in map.systems() {
        if system.id == origin {
            continue;
        }
        if ly_between(origin_at, (system.ly_x, system.ly_y, system.ly_z)) <= light_years {
            hits.push(system.id);
        }
    }
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_axis_step_is_one_light_year() {
        let distance = ly_between((0.0, 0.0, 0.0), (1.0, 0.0, 0.0));
        assert!((distance - 1.0).abs() < 0.0001, "{distance}");
        assert!(ly_between((0.0, 0.0, 0.0), (0.0, 3.0, 4.0)) - 5.0 < 0.001);
    }

    #[test]
    fn jita_reaches_perimeter_inside_five_ly_and_not_amarr() {
        let map = Map::load();
        let jita = map.get_name("Jita").unwrap();
        let perimeter = map.get_name("Perimeter").unwrap();
        let amarr = map.get_name("Amarr").unwrap();
        assert!(jita.station, "Jita has a station on the public chart");
        let near = ly_between(
            (jita.ly_x, jita.ly_y, jita.ly_z),
            (perimeter.ly_x, perimeter.ly_y, perimeter.ly_z),
        );
        let far = ly_between(
            (jita.ly_x, jita.ly_y, jita.ly_z),
            (amarr.ly_x, amarr.ly_y, amarr.ly_z),
        );
        assert!(near > 1.0 && near < 4.0, "Jita–Perimeter was {near} ly");
        assert!(far > 15.0, "Jita–Amarr was {far} ly");
        let five = systems_in_range(map, jita.id, 5.0);
        assert!(five.contains(&perimeter.id));
        assert!(!five.contains(&amarr.id));
        assert!(!five.contains(&jita.id));
        assert!(systems_in_range(map, jita.id, 0.0).is_empty());
        let ten = systems_in_range(map, jita.id, 10.0);
        assert!(!ten.contains(&amarr.id));
    }
}
