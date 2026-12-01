//! Local-channel lines from an EVE chat log.
//!
//! The listener in the header is the alt who owns the file. `Channel changed
//! to Local : <System>` is that alt's current solar system. Character names
//! in the body are not treated as locations.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalLine {
    pub listener: Option<String>,
    pub system: Option<String>,
}

pub fn read_local_line(line: &str) -> LocalLine {
    let trimmed = line.trim();
    if let Some(name) = field(trimmed, "Listener:") {
        return LocalLine {
            listener: plain_name(&name).filter(|value| accept_listener(value, false)),
            system: None,
        };
    }
    if let Some(system) = local_system(trimmed) {
        return LocalLine {
            listener: None,
            system: plain_name(&system),
        };
    }
    LocalLine {
        listener: None,
        system: None,
    }
}

fn field(line: &str, label: &str) -> Option<String> {
    let rest = line.split_once(label)?.1.trim();
    (!rest.is_empty()).then(|| rest.to_string())
}

fn local_system(line: &str) -> Option<String> {
    let lower = line.to_lowercase();
    let marker = "channel changed to local :";
    let at = lower.find(marker)?;
    let system = line[at + marker.len()..]
        .trim()
        .trim_matches(|ch: char| matches!(ch, '.' | ',' | ';' | ')' | '('));
    (!system.is_empty()).then(|| system.to_string())
}

fn plain_name(value: &str) -> Option<String> {
    let name = value.trim();
    if name.is_empty()
        || name.len() > 64
        || name
            .chars()
            .any(|ch| ch.is_control() || ch == '<' || ch == '>')
    {
        return None;
    }
    Some(name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_header_names_the_alt_and_the_system() {
        let listener = read_local_line("  Listener:        Example Pilot");
        assert_eq!(listener.listener.as_deref(), Some("Example Pilot"));
        let owned = read_local_header("Listener: Example Pilot\nSession started: 2026.11.29\n");
        assert_eq!(owned.as_deref(), Some("Example Pilot"));
        let system =
            read_local_line("[ 2026.11.29 12:00:01 ] EVE System > Channel changed to Local : Jita");
        assert_eq!(system.system.as_deref(), Some("Jita"));
        assert!(read_local_line("Example Other > hello").system.is_none());
        assert!(read_local_header("Listener: info\n").is_none());
        assert!(read_local_line("Listener: info").listener.is_none());
        assert_eq!(
            read_local_header("Listener: Example Pilot\n").as_deref(),
            Some("Example Pilot")
        );
    }
}

const JUNK_LISTENERS: &[&str] = &[
    "info", "listener", "session", "channel", "local", "none", "gamelog", "eve", "system",
    "unknown",
];

/// A `Listener:` header is a character name, not a log field such as "info".
/// A known linked character is accepted even when the name is a single short word.
pub fn accept_listener(name: &str, known: bool) -> bool {
    let name = name.trim();
    if name.is_empty()
        || name.chars().count() > 64
        || name
            .chars()
            .any(|ch| ch.is_control() || ch == '<' || ch == '>')
    {
        return false;
    }
    let lower = name.to_lowercase();
    if JUNK_LISTENERS.contains(&lower.as_str()) {
        return false;
    }
    if known {
        return true;
    }
    name.split_whitespace().count() >= 2 || name.chars().count() >= 6
}

/// The `Listener:` value from a log header, including a two-word character name.
pub fn read_local_header(text: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        let rest = trimmed.strip_prefix("Listener:")?.trim();
        if !accept_listener(rest, false) {
            return None;
        }
        return Some(rest.to_string());
    }
    None
}
