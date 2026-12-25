//! Remembered audio, subtitle and playback picks.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::Cap;

/// Remembered picks for one Movie or Episode. Unset keys are not written, so a
/// config without them keeps its shape.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct TrackChoice {
    /// Legacy mpv track ids: never read, since an id cannot identify a track across
    /// routes; kept so an older tbis reading this config still finds its picks.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle: Option<i64>,
    pub subtitle_off: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_key: Option<TrackKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subtitle_key: Option<TrackKey>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub secondary_key: Option<TrackKey>,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TrackKey {
    /// Only populated when the stream is the unchanged source container.
    pub source_index: Option<i64>,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub external: bool,
}

/// A remembered audio/subtitle language, scoped to one Series (or, as `TrackPrefs`'s
/// own fields, to the whole app). `subtitles_enabled: None` means "never picked at this
/// scope" -- distinct from `Some(false)`, an explicit off, so it falls through to a
/// wider scope instead of wrongly suppressing that scope's own subtitles.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct LanguagePref {
    #[serde(default)]
    pub audio_lang: Option<String>,
    #[serde(default)]
    pub subtitle_lang: Option<String>,
    #[serde(default)]
    pub subtitles_enabled: Option<bool>,
}

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ItemPlaybackPrefs {
    pub speed: Option<f64>,
    pub bitrate_set: bool,
    pub max_bitrate_mbps: Cap,
    pub subtitle_delay: Option<f64>,
}

/// One account's audio/subtitle and playback memory: exact per-item picks, a per-series
/// language (an Episode never played before still comes up in the language the rest
/// of its Series was watched in, without dragging that pick into an unrelated Series
/// or Movie), and an account-wide language of last resort for content with no series
/// (Movies) or no pick yet.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct TrackPrefs {
    #[serde(default)]
    pub memory: HashMap<String, TrackChoice>,
    #[serde(default)]
    pub playback: HashMap<String, ItemPlaybackPrefs>,
    #[serde(default)]
    pub series: HashMap<String, LanguagePref>,
    #[serde(default)]
    pub global: LanguagePref,
}

#[cfg(test)]
mod tests {
    use super::{Cap, ItemPlaybackPrefs, TrackPrefs};

    #[test]
    fn playback_preferences_preserve_old_track_memory() {
        let mut prefs: TrackPrefs =
            serde_json::from_str(r#"{"memory":{"episode":{"audio":2,"subtitle":3}},"global":{}}"#)
                .unwrap();
        assert!(prefs.playback.is_empty());
        assert_eq!(prefs.memory["episode"].audio, Some(2));
        prefs.playback.insert(
            "episode".into(),
            ItemPlaybackPrefs {
                speed: Some(1.5),
                bitrate_set: true,
                max_bitrate_mbps: Cap::Original,
                subtitle_delay: Some(-5.),
            },
        );
        let saved = serde_json::to_string(&prefs).unwrap();
        let loaded: TrackPrefs = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.memory["episode"].subtitle, Some(3));
        let item = loaded.playback["episode"];
        assert_eq!(item.speed, Some(1.5));
        assert!(item.bitrate_set);
        assert_eq!(item.max_bitrate_mbps, Cap::Original);
        assert_eq!(item.subtitle_delay, Some(-5.));
        assert!(!loaded.playback.contains_key("other"));
    }
}
