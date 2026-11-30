//! EVE writes chat logs as UTF-16LE with a BOM, and some tools rewrite them
//! as UTF-8. Decoding accepts both and does not stop the watcher on a bad byte.

/// Text of one log file. A leading BOM selects the encoding. Anything else
/// is UTF-8 when it is valid, and UTF-16LE when it is not.
pub fn decode_log(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return utf16_le(&bytes[2..]);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return utf16_be(&bytes[2..]);
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(rest).into_owned();
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => text.to_string(),
        Err(_) => utf16_le(bytes),
    }
}

fn utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|pair| u16::from_be_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

/// Bytes already read from a growing log, and any partial line at the cut.
#[derive(Debug, Default)]
#[allow(dead_code)]
pub struct Tail {
    pub offset: u64,
    pending: Vec<u8>,
}

impl Tail {
    /// New bytes from a file whose current length is `len`. A shorter file
    /// is a new session or a rotation, so the offset goes back to the start.
    #[allow(dead_code)]
    pub fn push(&mut self, len: u64, fresh: &[u8]) -> Vec<String> {
        if len < self.offset {
            self.offset = 0;
            self.pending.clear();
        }
        self.pending.extend_from_slice(fresh);
        self.offset = self.offset.saturating_add(fresh.len() as u64);
        let mut lines = Vec::new();
        while let Some(cut) = self.pending.iter().position(|byte| *byte == b'\n') {
            let mut row = self.pending.drain(..=cut).collect::<Vec<_>>();
            if row.last() == Some(&b'\n') {
                row.pop();
            }
            if row.last() == Some(&b'\r') {
                row.pop();
            }
            if !row.is_empty() {
                lines.push(decode_log(&row));
            }
        }
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf16(text: &str) -> Vec<u8> {
        let mut bytes = vec![0xFF, 0xFE];
        bytes.extend(text.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
        bytes
    }

    #[test]
    fn utf16_bom_and_utf8_both_decode() {
        let text = "Listener: Example Pilot\r\nChannel changed to Local : Jita\r\n";
        let decoded = decode_log(&utf16(text));
        assert!(decoded.contains("Example Pilot"));
        assert!(decoded.contains("Local : Jita"));
        assert_eq!(decode_log(b"plain utf-8 line"), "plain utf-8 line");
        let mut bom = vec![0xEF, 0xBB, 0xBF];
        bom.extend(b"utf-8");
        assert_eq!(decode_log(&bom), "utf-8");
    }

    #[test]
    fn a_shrunk_file_is_read_again_from_the_start() {
        let mut tail = Tail::default();
        let first = tail.push(11, b"alpha\nbeta\n");
        assert_eq!(first, vec!["alpha".to_string(), "beta".to_string()]);
        assert_eq!(tail.offset, 11);
        let rotated = tail.push(6, b"gamma\n");
        assert_eq!(rotated, vec!["gamma".to_string()]);
        let partial = tail.push(9, b"del");
        assert!(partial.is_empty());
        let rest = tail.push(12, b"ta\n");
        assert_eq!(rest, vec!["delta".to_string()]);
    }
}
