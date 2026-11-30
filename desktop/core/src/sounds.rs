//! Alert tones and the mute switch.
//!
//! The three built-in tones are short sine waves generated here. They are
//! not recordings. A custom file, when the pilot picks one, is played by
//! the shell from app data. Mute and a timed mute both silence sound and
//! desktop notifications. Preview ignores mute.

use serde::{Deserialize, Serialize};

pub const PING: &str = "ping";
pub const DEEP: &str = "deep";
pub const SOFT: &str = "soft";
pub const CUSTOM: &str = "custom";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SoundPrefs {
    #[serde(default)]
    pub muted: bool,
    #[serde(default)]
    pub mute_until: Option<u64>,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default = "default_hostile")]
    pub hostile: String,
    #[serde(default = "default_capital")]
    pub capital: String,
    #[serde(default)]
    pub custom: bool,
}

fn default_volume() -> f32 {
    0.6
}
fn default_hostile() -> String {
    PING.to_string()
}
fn default_capital() -> String {
    DEEP.to_string()
}

impl Default for SoundPrefs {
    fn default() -> Self {
        Self {
            muted: false,
            mute_until: None,
            volume: 0.6,
            hostile: PING.to_string(),
            capital: DEEP.to_string(),
            custom: false,
        }
    }
}

pub fn silenced(prefs: &SoundPrefs, now: u64) -> bool {
    if prefs.muted {
        return true;
    }
    prefs.mute_until.is_some_and(|until| now < until)
}

pub fn mute_deadline(now: u64, minutes: u16) -> Option<u64> {
    match minutes {
        15 | 30 | 60 => Some(now.saturating_add(u64::from(minutes) * 60)),
        _ => None,
    }
}

/// Capital and cyno share one tone. Everything else uses the hostile tone.
pub fn tone_id(kind: &str, prefs: &SoundPrefs) -> String {
    let chosen = if kind == "capital" || kind == "cyno" {
        prefs.capital.as_str()
    } else {
        prefs.hostile.as_str()
    };
    if chosen == CUSTOM && !prefs.custom {
        return if kind == "capital" || kind == "cyno" {
            DEEP.to_string()
        } else {
            PING.to_string()
        };
    }
    if matches!(chosen, PING | DEEP | SOFT | CUSTOM) {
        chosen.to_string()
    } else {
        PING.to_string()
    }
}

pub fn clamp_volume(volume: f32) -> f32 {
    if !volume.is_finite() {
        return 0.6;
    }
    volume.clamp(0.0, 1.0)
}

pub fn bundled_wav(id: &str) -> Option<Vec<u8>> {
    let (freq, millis) = match id {
        PING => (880.0, 140),
        DEEP => (196.0, 220),
        SOFT => (520.0, 110),
        _ => return None,
    };
    Some(wav_tone(freq, millis, 0.35))
}

pub fn wav_tone(freq_hz: f32, millis: u32, amplitude: f32) -> Vec<u8> {
    let rate = 22_050u32;
    let count = rate.saturating_mul(millis) / 1000;
    let mut pcm = Vec::with_capacity(count as usize * 2);
    for index in 0..count {
        let t = index as f32 / rate as f32;
        let fade = 1.0 - index as f32 / count.max(1) as f32;
        let wave = (2.0 * std::f32::consts::PI * freq_hz * t).sin();
        let sample = (amplitude * fade * wave * 32_767.0).clamp(-32_767.0, 32_767.0) as i16;
        pcm.extend(sample.to_le_bytes());
    }
    let mut bytes = Vec::with_capacity(44 + pcm.len());
    bytes.extend(b"RIFF");
    bytes.extend(((36 + pcm.len()) as u32).to_le_bytes());
    bytes.extend(b"WAVEfmt ");
    bytes.extend(16u32.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(1u16.to_le_bytes());
    bytes.extend(rate.to_le_bytes());
    bytes.extend((rate * 2).to_le_bytes());
    bytes.extend(2u16.to_le_bytes());
    bytes.extend(16u16.to_le_bytes());
    bytes.extend(b"data");
    bytes.extend((pcm.len() as u32).to_le_bytes());
    bytes.extend(pcm);
    bytes
}

pub fn audio_data_url(bytes: &[u8]) -> String {
    let mime = if bytes.starts_with(b"OggS") {
        "audio/ogg"
    } else if bytes.starts_with(b"ID3") || (bytes.len() > 1 && bytes[0] == 0xFF) {
        "audio/mpeg"
    } else {
        "audio/wav"
    };
    format!(
        "data:{mime};base64,{}",
        base64::Engine::encode(&base64::engine::general_purpose::STANDARD, bytes)
    )
}

pub fn acceptable_audio(name: &str, bytes: &[u8]) -> bool {
    let lower = name.to_ascii_lowercase();
    if bytes.is_empty() || bytes.len() > 1_500_000 {
        return false;
    }
    if lower.ends_with(".wav") {
        return bytes.starts_with(b"RIFF") && bytes.len() > 44;
    }
    if lower.ends_with(".ogg") {
        return bytes.starts_with(b"OggS");
    }
    if lower.ends_with(".mp3") {
        return bytes.starts_with(b"ID3")
            || (bytes.len() > 2 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mute_and_a_future_deadline_silence_alerts_and_round_trip() {
        let mut prefs = SoundPrefs::default();
        assert!(!silenced(&prefs, 1_000));
        prefs.muted = true;
        assert!(silenced(&prefs, 1_000));
        prefs.muted = false;
        prefs.mute_until = mute_deadline(1_000, 15);
        assert_eq!(prefs.mute_until, Some(1_000 + 15 * 60));
        assert!(silenced(&prefs, 1_000 + 10));
        assert!(!silenced(&prefs, 1_000 + 15 * 60));
        assert!(mute_deadline(1_000, 7).is_none());

        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: SoundPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded, prefs);
        let legacy =
            r#"{"muted":false,"volume":0.4,"hostile":"soft","capital":"deep","custom":false}"#;
        let old: SoundPrefs = serde_json::from_str(legacy).unwrap();
        assert_eq!(old.volume, 0.4);
        assert!(old.mute_until.is_none());
    }

    #[test]
    fn tones_follow_the_alert_kind_and_the_waves_are_real_wavs() {
        let mut prefs = SoundPrefs {
            hostile: SOFT.to_string(),
            capital: DEEP.to_string(),
            ..SoundPrefs::default()
        };
        assert_eq!(tone_id("hostile", &prefs), SOFT);
        assert_eq!(tone_id("cyno", &prefs), DEEP);
        assert_eq!(tone_id("capital", &prefs), DEEP);
        prefs.hostile = CUSTOM.to_string();
        assert_eq!(
            tone_id("hostile", &prefs),
            PING,
            "custom is unused until a file is stored"
        );
        prefs.custom = true;
        assert_eq!(tone_id("hostile", &prefs), CUSTOM);
        prefs.hostile = "https://evil.example/a.wav".into();
        assert_eq!(tone_id("hostile", &prefs), PING);

        let wav = bundled_wav(PING).unwrap();
        assert!(wav.starts_with(b"RIFF"));
        assert!(acceptable_audio("tone.wav", &wav));
        assert!(!acceptable_audio("notes.txt", b"hello"));
        assert!(!acceptable_audio("big.wav", &vec![0; 1_500_001]));
        assert_eq!(clamp_volume(2.0), 1.0);
        assert_eq!(clamp_volume(f32::NAN), 0.6);
    }
}
