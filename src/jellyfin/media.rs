//! Media tags: the formats worth calling out, read from an item's streams.

use super::types::{Conversion, Item, PlaybackItem, Route, StreamInfo};

impl Item {
    /// Special format tags (4K, HDR kind, premium audio, surround); see `media_tags`.
    pub fn media_tags(&self) -> Vec<&'static str> {
        media_tags(&self.media_streams)
    }
}

impl PlaybackItem {
    /// Special format tags shown beside the Player's clock; see `media_tags`. None for
    /// a conversion, which no longer has the file's formats.
    pub fn media_tags(&self) -> Vec<&'static str> {
        if self.stream.route.has_encoder() && self.stream.route != Route::Server(Conversion::Remux)
        {
            return Vec::new();
        }
        self.source()
            .map_or_else(Vec::new, |s| media_tags(&s.media_streams))
    }
}

/// Tags only for formats worth calling out, best first: 4K, HDR kind, premium audio,
/// surround layout (e.g. `4K`, `Dolby Vision`, `Dolby Atmos`, `7.1`). Plain HD/SD,
/// SDR, stereo, and ordinary codecs get none.
fn media_tags(streams: &[StreamInfo]) -> Vec<&'static str> {
    let mut tags = Vec::new();
    if let Some(video) = streams.iter().find(|s| s.kind == "Video") {
        let (w, h) = (video.width.unwrap_or(0), video.height.unwrap_or(0));
        if w >= 3200 || h >= 2000 {
            tags.push("4K");
        }
        let range = video.video_range_type.as_deref().unwrap_or_default();
        tags.extend(match range {
            _ if range.starts_with("DOVI") => Some("Dolby Vision"),
            "HDR10Plus" => Some("HDR10+"),
            "HDR10" => Some("HDR10"),
            "HLG" => Some("HLG"),
            _ if video.video_range.as_deref() == Some("HDR") => Some("HDR"),
            _ => None,
        });
    }
    let mut audio_streams = streams.iter().filter(|s| s.kind == "Audio");
    let audio = audio_streams
        .clone()
        .find(|s| s.is_default)
        .or_else(|| audio_streams.next());
    if let Some(audio) = audio {
        let text =
            |field: &Option<String>| field.as_deref().unwrap_or_default().to_ascii_lowercase();
        let (profile, title) = (text(&audio.profile), text(&audio.display_title));
        let atmos = profile.contains("atmos") || title.contains("atmos");
        tags.extend(match text(&audio.codec).as_str() {
            _ if atmos => Some("Dolby Atmos"),
            "truehd" => Some("Dolby TrueHD"),
            "eac3" => Some("Dolby Digital+"),
            "ac3" => Some("Dolby Digital"),
            "dts" if profile.contains("dts:x") || title.contains("dts:x") => Some("DTS:X"),
            "dts" if profile.contains("ma") => Some("DTS-HD MA"),
            "dts" => Some("DTS"),
            _ => None,
        });
        tags.extend(match audio.channels {
            Some(8) => Some("7.1"),
            Some(6) => Some("5.1"),
            _ => None,
        });
    }
    tags
}

#[cfg(test)]
mod tests {
    use super::{Conversion, Item, PlaybackItem, Route};

    #[test]
    fn a_converted_stream_claims_none_of_the_files_formats() {
        let mut item: PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Video", "Width": 3840, "Height": 1600, "VideoRangeType": "HDR10"},
            ]}]
        }))
        .unwrap();
        for (route, tags) in [
            (Route::DirectPlay, &["4K", "HDR10"][..]),
            (Route::Server(Conversion::Remux), &["4K", "HDR10"]),
            (Route::Server(Conversion::Video), &[]),
        ] {
            item.stream.route = route;
            assert_eq!(item.media_tags(), tags);
        }
    }

    #[test]
    fn media_tags_from_streams() {
        let item: Item = serde_json::from_value(serde_json::json!({
            "Id": "m", "Name": "Movie",
            "MediaStreams": [
                {"Type": "Video", "Width": 3840, "Height": 1600, "VideoRange": "HDR", "VideoRangeType": "DOVIWithHDR10"},
                {"Type": "Audio", "Codec": "eac3", "Channels": 6},
                {"Type": "Audio", "Codec": "truehd", "Profile": "TrueHD + Dolby Atmos", "Channels": 8, "IsDefault": true},
            ]
        }))
        .unwrap();
        assert_eq!(
            item.media_tags(),
            ["4K", "Dolby Vision", "Dolby Atmos", "7.1"]
        );

        let plain: Item = serde_json::from_value(serde_json::json!({
            "Id": "e", "Name": "Ep",
            "MediaStreams": [{"Type": "Video", "Width": 1920, "Height": 1080}, {"Type": "Audio", "Codec": "aac", "Channels": 2}]
        }))
        .unwrap();
        assert!(plain.media_tags().is_empty(), "1080p stereo is not special");
    }
}
