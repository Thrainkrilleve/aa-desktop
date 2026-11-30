//! Intel-channel lines.
//!
//! A line is scanned for New Eden system names, a hostile count, clear
//! words, and a short list of ship-class and cyno words. The match is the
//! text of the line, not a guess about who typed it.

use crate::new_eden::{Map, System};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntelHit {
    pub system_id: u32,
    pub system: String,
    pub count: u16,
    pub clear: bool,
    pub capital: bool,
    pub cyno: bool,
    pub gatecamp: bool,
    pub detail: String,
}

/// A jump, undock, or local-channel change is the pilot moving, not a report.
pub fn is_self_status(line: &str) -> bool {
    let lower = line.to_lowercase();
    lower.contains("jumping from ")
        || lower.contains("channel changed to local")
        || lower.contains("undocking from ")
        || lower.contains("accepted session")
}

/// Destination system of `(None) Jumping from X to Y`, when the line has one.
pub fn jump_destination(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    let marker = "jumping from ";
    let at = lower.find(marker)?;
    let rest = &line[at + marker.len()..];
    let (_, to) = rest.split_once(" to ")?;
    let name = to
        .trim()
        .trim_end_matches(|ch: char| matches!(ch, '.' | ',' | ';' | '\r'));
    let name = name.split_whitespace().next()?.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Name in `(Pilot)` after the timestamp. `(None)` is the game, not a pilot.
pub fn line_speaker(line: &str) -> Option<String> {
    let start = line.find("] (")? + 3;
    let rest = &line[start..];
    let end = rest.find(')')?;
    let name = rest[..end].trim();
    if name.is_empty() || name.eq_ignore_ascii_case("none") {
        return None;
    }
    Some(name.to_string())
}

pub fn parse_intel(map: &Map, line: &str) -> Vec<IntelHit> {
    if is_self_status(line) {
        return Vec::new();
    }
    let body = line_body(line);
    if body.is_empty() {
        return Vec::new();
    }
    let systems = map.systems_in(&body);
    if systems.is_empty() {
        return Vec::new();
    }
    let counted = strip_stamp(&body);
    let lower = counted.to_lowercase();
    let clear = has_word(&lower, &["clr", "clear", "empty", "nv"]);
    let capital = has_word(
        &lower,
        &[
            "titan",
            "supercarrier",
            "super",
            "dread",
            "dreadnought",
            "carrier",
            "fax",
            "rorqual",
            "capital",
        ],
    );
    let cyno = has_word(&lower, &["cyno", "covert cyno"]);
    let gatecamp = has_word(
        &lower,
        &[
            "gatecamp",
            "gate camp",
            "bubble",
            "dictor",
            "hictor",
            "recon",
        ],
    );
    let count = if clear { 0 } else { hostile_count(&lower) };
    systems
        .into_iter()
        .map(|system| hit(system, count, clear, capital, cyno, gatecamp, &body))
        .collect()
}

fn hit(
    system: &System,
    count: u16,
    clear: bool,
    capital: bool,
    cyno: bool,
    gatecamp: bool,
    body: &str,
) -> IntelHit {
    let mut bits = Vec::new();
    if clear {
        bits.push("clear");
    } else if count > 0 {
        bits.push("hostile");
    }
    if capital {
        bits.push("capital");
    }
    if cyno {
        bits.push("cyno");
    }
    if gatecamp {
        bits.push("gatecamp");
    }
    let detail = if bits.is_empty() {
        trim_detail(body)
    } else {
        format!("{} · {}", bits.join(" "), trim_detail(body))
    };
    IntelHit {
        system_id: system.id,
        system: system.name.clone(),
        count,
        clear,
        capital,
        cyno,
        gatecamp,
        detail,
    }
}

fn strip_stamp(body: &str) -> String {
    let trimmed = body.trim();
    if let Some(rest) = trimmed.strip_prefix('[') {
        if let Some(end) = rest.find(']') {
            return rest[end + 1..].trim().to_string();
        }
    }
    trimmed.to_string()
}

fn line_body(line: &str) -> String {
    let trimmed = line.trim();
    if let Some((_, message)) = trimmed.rsplit_once('>') {
        return message.trim().to_string();
    }
    trimmed.to_string()
}

fn has_word(lower: &str, words: &[&str]) -> bool {
    words.iter().any(|word| contains_term(lower, word))
}

fn contains_term(hay: &str, term: &str) -> bool {
    let bytes = hay.as_bytes();
    let mut from = 0;
    while let Some(pos) = hay[from..].find(term) {
        let at = from + pos;
        let end = at + term.len();
        let before = at == 0 || !bytes[at - 1].is_ascii_alphanumeric();
        let after = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before && after {
            return true;
        }
        // Advance one character, not one byte, so a failed match inside a
        // multi-byte character does not slice the string in the middle.
        from = hay[at..]
            .chars()
            .next()
            .map(|ch| at + ch.len_utf8())
            .unwrap_or(hay.len());
    }
    false
}

fn hostile_count(lower: &str) -> u16 {
    let bytes = lower.as_bytes();
    let mut best = 0u16;
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index].is_ascii_digit() {
            let start = index;
            while index < bytes.len() && bytes[index].is_ascii_digit() {
                index += 1;
            }
            if let Ok(value) = lower[start..index].parse::<u16>() {
                if value > 0 && value < 1000 {
                    best = best.max(value);
                }
            }
            continue;
        }
        index += 1;
    }
    best
}

fn trim_detail(body: &str) -> String {
    let text = body.trim();
    if text.len() <= 160 {
        return text.to_string();
    }
    // `String::truncate` panics unless the index is a char boundary. A bullet,
    // em dash, or CJK character that straddles byte 160 used to abort the watcher.
    let mut end = 160;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_clears_and_ship_words_stay_with_the_system() {
        let map = Map::load();
        let hostile = parse_intel(
            map,
            "[ 2026.11.29 12:00:00 ] Intel > 10 in Jita dictor cyno",
        );
        assert_eq!(hostile.len(), 1);
        assert_eq!(hostile[0].system, "Jita");
        assert_eq!(hostile[0].count, 10);
        let jump = "[ 2026.11.30 23:16:27 ] (None) Jumping from Hirtamon to Ansila";
        assert!(is_self_status(jump));
        assert_eq!(jump_destination(jump).as_deref(), Some("Ansila"));
        assert!(line_speaker(jump).is_none());
        assert!(
            parse_intel(map, jump).is_empty(),
            "a self jump is not hostile intel, even though the clock contains numbers"
        );
        assert!(parse_intel(
            map,
            "[ 2026.11.30 23:16:27 ] (Example Pilot) Jumping from Hirtamon to Ansila"
        )
        .is_empty());
        assert_eq!(
            line_speaker("[ 2026.11.30 23:16:27 ] (Example Pilot) Jumping from Hirtamon to Ansila")
                .as_deref(),
            Some("Example Pilot")
        );
        assert!(hostile[0].cyno);
        assert!(hostile[0].gatecamp);
        assert!(!hostile[0].clear);

        let clear = parse_intel(map, "Perimeter clr");
        assert!(clear[0].clear);
        assert_eq!(clear[0].count, 0);

        let nv = parse_intel(map, "Jita nv");
        assert!(nv[0].clear);

        let capital = parse_intel(map, "titan on Amarr gate");
        assert_eq!(capital[0].system, "Amarr");
        assert!(capital[0].capital);
    }

    #[test]
    fn multibyte_lines_that_cross_the_trim_boundary_do_not_panic() {
        let map = Map::load();
        for mark in ["•", "—", "漢", "Я", "🚀"] {
            let mut body = "Jita ".to_string();
            while body.len() < 160 {
                body.push('x');
            }
            let start = 160 - (mark.len() - 1);
            body.truncate(start);
            body.push_str(mark);
            assert!(
                !body.is_char_boundary(160),
                "{mark} should straddle byte 160, len {}",
                body.len()
            );
            let hits = parse_intel(map, &body);
            assert_eq!(hits.len(), 1, "{mark}");
            assert_eq!(hits[0].system, "Jita");
            assert!(hits[0].detail.is_char_boundary(hits[0].detail.len()));
            assert!(hits[0].detail.chars().count() > 0);
        }
    }
}
