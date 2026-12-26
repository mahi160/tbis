//! Types of the values Settings edits.

use serde::{Deserialize, Serialize};

use super::LanguagePref;
use crate::jellyfin::{Item, Kind};
use crate::shaders::ShaderProfile;

/// Everything the Settings pages edit, as one value.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Preferred languages; below per-item/per-Series memory, above the app-wide
    /// learned language.
    pub language: LanguagePref,
    /// Text-subtitle look, for the Player and PiP.
    pub subtitles: SubtitleStyle,
    /// Streaming cap.
    pub max_bitrate_mbps: Cap,
    /// Upscaling shaders the Player starts with.
    pub shaders: ShaderProfile,
    /// mpv rendering profile the Player starts with.
    pub video_quality: VideoQuality,
    /// Player seek distances.
    pub seek: SeekSteps,
    /// Theme name; `None` is the default theme. See `theme::active`.
    pub theme: Option<String>,
    /// The user's own theme JSON as pasted or imported; `theme::CUSTOM` selects it.
    /// Kept by Reset, like mpv.conf.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub custom_theme: Option<String>,
    pub hide_spoilers: HideSpoilers,
    pub backdrops: ShowBackdrops,
    pub home_layout: HomeLayout,
    /// Movies and Series as one grid, or with a tab per Library.
    pub library_grouping: LibraryGrouping,
    /// Audio passthrough and loudness normalization, for the Player and PiP.
    pub audio: AudioStyle,
    pub auto_skip: AutoSkip,
}

/// The number that stands for Auto on disk: a build without Auto reads it as a cap no
/// file reaches.
const AUTO_MBPS: u32 = 1000;

/// A streaming cap, saved as `null`, `AUTO_MBPS` or the Mbps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(from = "Option<u32>", into = "Option<u32>")]
pub enum Cap {
    /// Plays the original file.
    #[default]
    Original,
    /// The one fitting the connection, chosen at each load.
    Auto,
    Mbps(u32),
}

impl From<Option<u32>> for Cap {
    fn from(mbps: Option<u32>) -> Self {
        match mbps {
            None => Self::Original,
            Some(AUTO_MBPS) => Self::Auto,
            Some(mbps) => Self::Mbps(mbps),
        }
    }
}

impl From<Cap> for Option<u32> {
    fn from(cap: Cap) -> Self {
        match cap {
            Cap::Original => None,
            Cap::Auto => Some(AUTO_MBPS),
            Cap::Mbps(mbps) => Some(mbps),
        }
    }
}

/// Streaming caps offered in Settings and the Player.
pub const BITRATE_CAPS: [(Cap, &str); 7] = [
    (Cap::Auto, "Auto"),
    (Cap::Original, "Original"),
    (Cap::Mbps(40), "40 Mbps"),
    (Cap::Mbps(20), "20 Mbps"),
    (Cap::Mbps(10), "10 Mbps"),
    (Cap::Mbps(4), "4 Mbps"),
    (Cap::Mbps(2), "2 Mbps"),
];

/// Blur the stills and hide the descriptions of unwatched Episodes (Settings).
/// Also an app global, so Episode lists read the live value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct HideSpoilers(pub bool);

impl gpui_kit::Global for HideSpoilers {}

impl HideSpoilers {
    /// Whether `item`'s still and description are withheld. Every page showing an
    /// Episode asks here, so none gives away what another hides.
    pub fn hides(self, item: &Item) -> bool {
        self.0 && item.kind == Kind::Episode && !item.user_data.played
    }
}

impl Default for HideSpoilers {
    fn default() -> Self {
        Self(true)
    }
}

/// Skip intros and credits without asking (Settings).
/// Also an app global, so the Player reads the live value.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct AutoSkip(pub bool);

impl gpui_kit::Global for AutoSkip {}

impl Default for AutoSkip {
    fn default() -> Self {
        Self(true)
    }
}

/// Dimmed library backdrops behind Home, Movies and Series (Settings); on by default.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ShowBackdrops(pub bool);

impl Default for ShowBackdrops {
    fn default() -> Self {
        Self(true)
    }
}

/// Text-subtitle styling; image subtitles (PGS/VobSub) keep their own look.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct SubtitleStyle {
    /// Percent of mpv's default size.
    pub scale: u16,
    /// `#RRGGBB`.
    pub color: String,
    /// Vertical position, 100 = mpv's default bottom placement, lower is higher up.
    pub position: u8,
    /// Dark box behind the text instead of an outline.
    pub background: bool,
}

impl Default for SubtitleStyle {
    fn default() -> Self {
        Self {
            scale: 100,
            color: "#FFFFFF".into(),
            position: 100,
            background: false,
        }
    }
}

impl SubtitleStyle {
    /// mpv options applying this style, shared by the Player and PiP.
    pub fn mpv_options(&self) -> [(&'static str, String); 4] {
        [
            ("sub-scale", format!("{}", f64::from(self.scale) / 100.)),
            ("sub-color", self.color.clone()),
            ("sub-pos", self.position.to_string()),
            (
                "sub-border-style",
                if self.background {
                    "background-box"
                } else {
                    "outline-and-shadow"
                }
                .into(),
            ),
        ]
    }
}

/// mpv rendering profile the Player starts with (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum VideoQuality {
    Fast,
    Balanced,
    #[default]
    High,
}

impl VideoQuality {
    pub const ALL: [Self; 3] = [Self::Fast, Self::Balanced, Self::High];

    pub fn label(self) -> &'static str {
        match self {
            Self::Fast => "Fast",
            Self::Balanced => "Balanced",
            Self::High => "High",
        }
    }

    /// mpv built-in profile to apply; `None` keeps mpv's defaults.
    pub fn mpv_profile(self) -> Option<&'static str> {
        match self {
            Self::Fast => Some("fast"),
            Self::Balanced => None,
            Self::High => Some("high-quality"),
        }
    }
}

/// How Home arranges its rows (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum HomeLayout {
    /// A Hero, Continue Watching, Next Up, then one row per Library.
    #[default]
    Modern,
    /// Continue Watching, Next Up, then Movies and Series rows merged from every Library.
    // configs saved before the rename say "Default"
    #[serde(alias = "Default")]
    Simple,
}

impl HomeLayout {
    pub const ALL: [Self; 2] = [Self::Modern, Self::Simple];

    pub fn label(self) -> &'static str {
        match self {
            Self::Modern => "Modern",
            Self::Simple => "Simple",
        }
    }
}

/// How the Movies and Series pages show several Libraries of one kind (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum LibraryGrouping {
    /// One grid merged from every Library.
    #[default]
    Merged,
    /// Tabs: All, then one per Library.
    Separate,
}

impl LibraryGrouping {
    pub const ALL: [Self; 2] = [Self::Merged, Self::Separate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Merged => "Merged",
            Self::Separate => "Separate",
        }
    }
}

/// Bitstream passthrough to an AV receiver, and loudness normalization (Settings).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AudioStyle {
    /// AC3/DTS/E-AC3 sent to the receiver undecoded, in CoreAudio exclusive mode.
    pub passthrough: bool,
    /// "Night mode": mpv's `dynaudnorm` af filter evens out quiet and loud passages.
    pub loudness_norm: bool,
}

impl AudioStyle {
    /// mpv options applying this style, shared by the Player and PiP.
    pub fn mpv_options(&self) -> Vec<(&'static str, String)> {
        let mut options = vec![
            (
                "audio-spdif",
                if self.passthrough {
                    "ac3,dts,eac3".to_string()
                } else {
                    String::new()
                },
            ),
            (
                "af",
                if self.loudness_norm {
                    "dynaudnorm".to_string()
                } else {
                    String::new()
                },
            ),
        ];
        // only when on, so a user's own `audio-exclusive` in mpv.conf still applies
        if self.passthrough {
            options.push(("audio-exclusive", "yes".to_string()));
        }
        options
    }
}

/// Seconds per seek: `short` for arrows (and media keys), `long` for Option+arrows.
/// Also an app global, so the Player and shortcuts help read the live values.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SeekSteps {
    pub short: u32,
    pub long: u32,
}

impl Default for SeekSteps {
    fn default() -> Self {
        Self {
            short: 10,
            long: 60,
        }
    }
}

impl gpui_kit::Global for SeekSteps {}

#[cfg(test)]
mod tests {
    use super::{AudioStyle, Cap, HideSpoilers};

    #[test]
    fn only_unwatched_episodes_are_spoilers_and_only_while_hidden() {
        for (kind, played, hide, withheld) in [
            ("Episode", false, true, true),
            ("Episode", true, true, false),
            ("Episode", false, false, false),
            ("Movie", false, true, false),
            ("Series", false, true, false),
        ] {
            let item = serde_json::from_value(serde_json::json!({
                "Id": "i", "Name": "n", "Type": kind, "UserData": {"Played": played},
            }))
            .unwrap();
            assert_eq!(HideSpoilers(hide).hides(&item), withheld, "{kind} {played}");
        }
    }

    #[test]
    fn cap_keeps_its_saved_form() {
        for (saved, cap) in [
            ("null", Cap::Original),
            ("1000", Cap::Auto),
            ("8", Cap::Mbps(8)),
        ] {
            assert_eq!(serde_json::from_str::<Cap>(saved).unwrap(), cap);
            assert_eq!(serde_json::to_string(&cap).unwrap(), saved);
        }
    }

    #[test]
    fn audio_exclusive_is_set_only_with_passthrough() {
        let exclusive = |passthrough| {
            AudioStyle {
                passthrough,
                loudness_norm: false,
            }
            .mpv_options()
            .into_iter()
            .find(|(name, _)| *name == "audio-exclusive")
            .map(|(_, value)| value)
        };
        assert_eq!(
            exclusive(false),
            None,
            "leaves the user's mpv.conf in charge"
        );
        assert_eq!(exclusive(true).as_deref(), Some("yes"));
    }
}
