//! Which subtitle a load should show, and the track list of a capped conversion.
//!
//! A conversion carries none of the file's subtitle tracks, so the server draws the
//! picked one into the picture. The Player's list still offers them all, numbered as
//! Direct Play numbers them: the file's own come first, and mpv's (the sidecars it was
//! given) follow.

use crate::config::{LanguagePref, TrackPrefs};
use crate::jellyfin::{PlaybackItem, ServerStream};
use crate::mpv::{Track, TrackKind};

use super::tracks::{find_track, indexed, track_by_lang};

/// The subtitle this item's remembered pick, else a language preference, asks for:
/// `None` when neither has an opinion, `Some(None)` for off. The language comes from
/// this Series' own pick, then Settings, then the app-wide last pick (a Movie, or a
/// Series never configured, skips the first).
pub(super) fn wanted(
    tracks: &[Track],
    item: &PlaybackItem,
    prefs: &TrackPrefs,
    preferred: &LanguagePref,
) -> Option<Option<i64>> {
    if let Some(choice) = prefs.memory.get(&item.id) {
        if choice.subtitle_off {
            return Some(None);
        }
        if let Some(key) = &choice.subtitle_key {
            let by_index = indexed(&item.stream, TrackKind::Subtitle);
            return Some(find_track(tracks, TrackKind::Subtitle, key, by_index));
        }
    }
    let series = (item.series_id.as_ref()).and_then(|id| prefs.series.get(id));
    let enabled = series
        .and_then(|p| p.subtitles_enabled)
        .or(preferred.subtitles_enabled)
        .or(prefs.global.subtitles_enabled)
        .unwrap_or(false);
    // language from the same scope that decided subtitles are on
    let lang = series
        .and_then(|p| p.subtitle_lang.as_deref())
        .or_else(|| {
            preferred
                .subtitles_enabled
                .and(preferred.subtitle_lang.as_deref())
        })
        .or(prefs.global.subtitle_lang.as_deref());
    track_by_lang(tracks, TrackKind::Subtitle, lang)
        .filter(|_| enabled)
        .map(Some)
}

/// The stream index to have drawn into a conversion: the wanted track, else the
/// server's default. `None` for off and for sidecars, which mpv shows itself.
pub(super) fn burn_in(
    item: &PlaybackItem,
    prefs: &TrackPrefs,
    preferred: &LanguagePref,
) -> Option<i64> {
    let streams = item.subtitle_streams();
    let tracks: Vec<Track> = (1..)
        .zip(&streams)
        .map(|(id, stream)| track(TrackKind::Subtitle, id, stream, false))
        .collect();
    let index = match wanted(&tracks, item, prefs, preferred) {
        Some(id) => id.and_then(|id| burnable(item, id)),
        None => item.default_subtitle_index(),
    };
    index.filter(|index| streams.iter().any(|s| s.index == *index && !s.external))
}

/// The stream index behind list entry `id`, if only the server can show it.
pub(super) fn burnable(item: &PlaybackItem, id: i64) -> Option<i64> {
    let at = usize::try_from(id - 1).ok()?;
    let stream = item.subtitle_streams().into_iter().nth(at)?;
    (!stream.external).then_some(stream.index)
}

/// How many list entries come before mpv's own subtitle tracks.
fn drawn_by_server(item: &PlaybackItem) -> i64 {
    if item.stream.drawn.is_none() {
        return 0;
    }
    item.subtitle_streams()
        .iter()
        .filter(|s| !s.external)
        .count() as i64
}

/// mpv's `sid` for list entry `id`; `None` for off and for one the server draws.
pub(super) fn mpv_id(item: &PlaybackItem, id: Option<i64>) -> Option<i64> {
    let offset = drawn_by_server(item);
    id.filter(|id| *id > offset).map(|id| id - offset)
}

/// mpv's track list as the Player offers it.
pub(super) fn listed(item: &PlaybackItem, mut tracks: Vec<Track>) -> Vec<Track> {
    let Some(drawn) = item.stream.drawn else {
        return tracks;
    };
    let offset = drawn_by_server(item);
    for t in &mut tracks {
        if t.kind == TrackKind::Subtitle {
            t.id += offset;
        }
    }
    let own = (1..)
        .zip(item.subtitle_streams())
        .filter(|(_, s)| !s.external)
        .map(|(id, stream)| {
            track(
                TrackKind::Subtitle,
                id,
                &stream,
                drawn == Some(stream.index),
            )
        });
    tracks.splice(0..0, own);
    tracks
}

/// A stream the server describes, as list entry `id`.
pub(super) fn track(kind: TrackKind, id: i64, stream: &ServerStream, selected: bool) -> Track {
    Track {
        id,
        kind,
        label: stream.title.clone(),
        title: stream.name.clone(),
        selected,
        secondary: false,
        lang: stream.lang.clone(),
        external: stream.external.then(String::new),
        ff_index: stream.file_index,
    }
}

#[cfg(test)]
mod tests {
    use super::{burn_in, burnable, listed, mpv_id};
    use crate::config::{LanguagePref, TrackChoice, TrackKey, TrackPrefs};
    use crate::jellyfin::PlaybackItem;
    use crate::mpv::{Track, TrackKind};

    /// A sidecar first, as some servers index them, then two tracks in the file.
    fn item() -> PlaybackItem {
        serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "DefaultSubtitleStreamIndex": 2, "MediaStreams": [
                {"Type": "Subtitle", "Index": 0, "IsExternal": true, "Language": "fre"},
                {"Type": "Video", "Index": 1},
                {"Type": "Subtitle", "Index": 2, "Language": "eng", "DisplayTitle": "Forced"},
                {"Type": "Subtitle", "Index": 3, "Language": "ara", "DisplayTitle": "Arabic"},
            ]}]
        }))
        .unwrap()
    }

    /// A remembered pick of the file's stream `index`, or off.
    fn picked(index: Option<i64>, lang: &str, external: bool) -> TrackPrefs {
        let mut prefs = TrackPrefs::default();
        let choice = TrackChoice {
            subtitle_off: index.is_none() && !external,
            subtitle_key: (index.is_some() || external).then(|| TrackKey {
                source_index: index,
                title: None,
                lang: Some(lang.into()),
                external,
            }),
            ..Default::default()
        };
        prefs.memory.insert("m".into(), choice);
        prefs
    }

    #[test]
    fn a_conversion_draws_the_pick_else_the_preference_else_the_server_default() {
        let item = item();
        let none = LanguagePref::default();
        let burn = |prefs: &TrackPrefs, preferred: &LanguagePref| burn_in(&item, prefs, preferred);

        assert_eq!(burn(&TrackPrefs::default(), &none), Some(2));
        // a pick holds the file's own number: the sidecar puts the server one ahead
        assert_eq!(burn(&picked(Some(2), "ara", false), &none), Some(3));
        assert_eq!(burn(&picked(None, "eng", false), &none), None);
        // the sidecar is mpv's to show, so nothing is drawn over it
        assert_eq!(burn(&picked(Some(0), "fre", true), &none), None);
        let arabic = LanguagePref {
            audio_lang: None,
            subtitle_lang: Some("ara".into()),
            subtitles_enabled: Some(true),
        };
        assert_eq!(burn(&TrackPrefs::default(), &arabic), Some(3));
    }

    #[test]
    fn a_conversion_lists_every_track_under_direct_play_numbers() {
        let mut item = item();
        item.stream.drawn = Some(Some(3));
        // all mpv has is the sidecar it was given
        let sidecar = Track {
            id: 1,
            kind: TrackKind::Subtitle,
            label: "French".into(),
            title: None,
            selected: false,
            secondary: false,
            lang: Some("fre".into()),
            external: Some("sidecar.srt".into()),
            ff_index: Some(0),
        };
        let tracks = listed(&item, vec![sidecar]);
        let shown: Vec<_> = tracks
            .iter()
            .map(|t| (t.id, t.label.as_str(), t.selected))
            .collect();
        assert_eq!(
            shown,
            [
                (1, "Forced", false),
                (2, "Arabic", true),
                (3, "French", false)
            ]
        );

        // the numbers mpv will use in Direct Play, which a pick is remembered by
        assert_eq!(tracks[0].ff_index, Some(1));
        assert_eq!(tracks[1].ff_index, Some(2));
        assert_eq!(burnable(&item, 2), Some(3));
        assert_eq!(burnable(&item, 3), None);
        assert_eq!(mpv_id(&item, Some(2)), None);
        assert_eq!(mpv_id(&item, Some(3)), Some(1));
        assert_eq!(mpv_id(&item, None), None);
    }

    #[test]
    fn direct_play_keeps_mpvs_own_list_and_numbers() {
        let item = item();
        assert!(listed(&item, Vec::new()).is_empty());
        assert_eq!(mpv_id(&item, Some(2)), Some(2));
    }
}
