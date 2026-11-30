//! Clipboard text from the EVE client.
//!
//! A D-scan is tab-separated. A local list is one pilot name per line.
//! Nothing here reads the clipboard or the network. On-grid means the
//! measured distance is 100 km or less. An AU reading is off the grid.

use serde::Serialize;

pub const ON_GRID_METERS: f64 = 100_000.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanKind {
    Dscan,
    Local,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DscanHit {
    pub type_id: i64,
    pub name: String,
    pub group: String,
    pub class_name: String,
    pub distance_m: Option<f64>,
    pub on_grid: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassCount {
    pub class_name: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DscanReport {
    pub hits: Vec<DscanHit>,
    pub classes: Vec<ClassCount>,
    pub on_grid: u32,
    pub off_grid: u32,
    pub summary: String,
}

pub fn classify(text: &str) -> ScanKind {
    let cleaned = normalize(text);
    let mut dscan = 0;
    let mut names = 0;
    for line in cleaned.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if parse_dscan_line(line).is_some() {
            dscan += 1;
        } else if local_name(line).is_some() {
            names += 1;
        }
    }
    if dscan > 0 && dscan >= names {
        ScanKind::Dscan
    } else if names > 0 {
        ScanKind::Local
    } else {
        ScanKind::Unknown
    }
}

pub fn parse_dscan(text: &str) -> DscanReport {
    let cleaned = normalize(text);
    let mut hits = Vec::new();
    for line in cleaned.lines() {
        if let Some(hit) = parse_dscan_line(line.trim()) {
            hits.push(hit);
        }
    }
    let mut classes: Vec<ClassCount> = Vec::new();
    for hit in &hits {
        if let Some(row) = classes
            .iter_mut()
            .find(|row| row.class_name == hit.class_name)
        {
            row.count += 1;
        } else {
            classes.push(ClassCount {
                class_name: hit.class_name.clone(),
                count: 1,
            });
        }
    }
    let on_grid = hits.iter().filter(|hit| hit.on_grid).count() as u32;
    let off_grid = hits.len() as u32 - on_grid;
    let summary = summary_line(&classes, on_grid, off_grid);
    DscanReport {
        hits,
        classes,
        on_grid,
        off_grid,
        summary,
    }
}

pub fn parse_local(text: &str) -> Vec<String> {
    let cleaned = normalize(text);
    let mut names = Vec::new();
    for line in cleaned.lines() {
        let Some(name) = local_name(line.trim()) else {
            continue;
        };
        if !names.iter().any(|existing: &String| existing == &name) {
            names.push(name);
        }
    }
    names
}

pub fn ship_class(group: &str) -> &'static str {
    match group.trim().to_ascii_lowercase().as_str() {
        "titan"
        | "supercarrier"
        | "carrier"
        | "dreadnought"
        | "force auxiliary"
        | "capital industrial ship" => "Capitals",
        "battleship" | "marauder" | "black ops" => "Battleships",
        "combat battlecruiser" | "attack battlecruiser" | "command ship" | "battlecruiser" => {
            "Battlecruisers"
        }
        "heavy assault cruiser"
        | "heavy interdiction cruiser"
        | "logistics"
        | "strategic cruiser"
        | "recon ship"
        | "cruiser" => "Cruisers",
        "interdictor" | "command destroyer" | "tactical destroyer" | "destroyer" => "Destroyers",
        "assault frigate"
        | "interceptor"
        | "electronic attack ship"
        | "logistics frigate"
        | "covert ops"
        | "stealth bomber"
        | "expedition frigate"
        | "frigate" => "Frigates",
        "industrial"
        | "freighter"
        | "jump freighter"
        | "mining barge"
        | "exhumer"
        | "hauler"
        | "transport ship"
        | "blockade runner"
        | "industrial command ship" => "Industrial",
        "capsule" => "Capsules",
        "citadel" | "engineering complex" | "refinery" | "control tower" => "Structures",
        _ => "Other",
    }
}

fn normalize(text: &str) -> String {
    text.replace('\u{00a0}', " ").replace('\r', "")
}

fn parse_dscan_line(line: &str) -> Option<DscanHit> {
    if !line.contains('\t') {
        return None;
    }
    let parts: Vec<&str> = line
        .split('\t')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    let (type_id, name, group, distance) = if parts.len() >= 4 && parts[0].parse::<i64>().is_ok() {
        (
            parts[0].parse().ok()?,
            parts[1].to_string(),
            parts[2].to_string(),
            parts[3],
        )
    } else if parts.len() >= 3 && parts[0].parse::<i64>().is_err() {
        (0, parts[0].to_string(), parts[1].to_string(), parts[2])
    } else {
        return None;
    };
    if name.is_empty() || group.is_empty() {
        return None;
    }
    let (distance_m, on_grid) = parse_distance(distance);
    Some(DscanHit {
        type_id,
        name,
        class_name: ship_class(&group).to_string(),
        group,
        distance_m,
        on_grid,
    })
}

fn parse_distance(text: &str) -> (Option<f64>, bool) {
    let lower = text.trim().to_ascii_lowercase().replace(',', "");
    let Some(number) = leading_number(&lower) else {
        return (None, false);
    };
    if lower.contains("au") {
        return (Some(number * 149_597_870_700.0), false);
    }
    if lower.contains("km") {
        let meters = number * 1_000.0;
        return (Some(meters), meters <= ON_GRID_METERS);
    }
    let meters = number;
    (Some(meters), meters <= ON_GRID_METERS)
}

fn leading_number(text: &str) -> Option<f64> {
    let token = text.split_whitespace().next()?;
    token.parse().ok()
}

fn local_name(line: &str) -> Option<String> {
    if line.contains('\t') || line.contains("://") {
        return None;
    }
    if line.eq_ignore_ascii_case("local")
        || line.eq_ignore_ascii_case("pilot")
        || line.eq_ignore_ascii_case("name")
        || line.eq_ignore_ascii_case("character")
    {
        return None;
    }
    if line.chars().count() < 3 || line.chars().count() > 37 {
        return None;
    }
    if line.chars().any(|ch| ch.is_control()) {
        return None;
    }
    Some(line.to_string())
}

fn summary_line(classes: &[ClassCount], on_grid: u32, off_grid: u32) -> String {
    let mut parts = Vec::new();
    for row in classes {
        parts.push(format!("{} {}", row.count, short_class(&row.class_name)));
    }
    if parts.is_empty() {
        return "D-Scan: nothing recognized".to_string();
    }
    format!(
        "D-Scan: {} · {on_grid} on grid, {off_grid} off",
        parts.join(", ")
    )
}

fn short_class(name: &str) -> &str {
    match name {
        "Capitals" => "Cap",
        "Battleships" => "BS",
        "Battlecruisers" => "BC",
        "Cruisers" => "Cruiser",
        "Destroyers" => "Destroyer",
        "Frigates" => "Frigate",
        "Industrial" => "Industrial",
        "Capsules" => "Pod",
        "Structures" => "Structure",
        _ => "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
11186\tAbaddon\tBattleship\t45 km\n\
11985\tThorax\tCruiser\t12,345 m\n\
23757\tRorqual\tCapital Industrial Ship\t1.2 AU\n\
670\tCapsule\tCapsule\t8,000 m\n";

    #[test]
    fn a_dscan_groups_by_class_and_splits_the_grid() {
        assert_eq!(classify(SAMPLE), ScanKind::Dscan);
        let report = parse_dscan(SAMPLE);
        assert_eq!(report.hits.len(), 4);
        assert_eq!(report.on_grid, 3);
        assert_eq!(report.off_grid, 1);
        let battleships = report
            .classes
            .iter()
            .find(|row| row.class_name == "Battleships")
            .unwrap();
        assert_eq!(battleships.count, 1);
        assert!(report
            .classes
            .iter()
            .any(|row| row.class_name == "Capitals"));
        assert!(report.summary.contains("1 BS"));
        assert!(report.summary.contains("3 on grid"));
        assert_eq!(ship_class("Interceptor"), "Frigates");
        assert_eq!(ship_class("Citadel"), "Structures");
    }

    #[test]
    fn a_local_list_is_names_only_and_tabs_are_not_pilots() {
        let text = "Local\nExample Pilot\nExample Pilot\nOther Pilot\n";
        assert_eq!(classify(text), ScanKind::Local);
        assert_eq!(
            parse_local(text),
            vec!["Example Pilot".to_string(), "Other Pilot".to_string()]
        );
        assert_eq!(classify("   \n"), ScanKind::Unknown);
        assert!(parse_local(SAMPLE).is_empty());
    }

    #[test]
    fn eve_clipboard_text_keeps_crlf_nbsp_and_optional_ids() {
        let dscan = "Merlin\u{00a0}\tFrigate\t45 km\r\nCapsule\tCapsule\t-\r\n603\tRifter\tFrigate\t12 AU\r\n";
        assert_eq!(classify(dscan), ScanKind::Dscan);
        let report = parse_dscan(dscan);
        assert_eq!(report.hits.len(), 3);
        assert!(report
            .hits
            .iter()
            .any(|hit| hit.name == "Merlin" && hit.on_grid));
        assert!(report.hits.iter().any(|hit| hit.name == "Merlin"));
        assert!(report
            .hits
            .iter()
            .any(|hit| hit.name == "Capsule" && hit.distance_m.is_none()));
        assert!(report
            .hits
            .iter()
            .any(|hit| hit.name == "Rifter" && !hit.on_grid));
        let local = "Example Pilot\r\nExample\u{00a0}Pilot\r\nOther Pilot\r\n";
        assert_eq!(classify(local), ScanKind::Local);
        assert_eq!(parse_local(local).len(), 2);
    }
}
