//! Which subtitle a load should show, and the track list of a capped conversion.
//!
//! A conversion carries one audio track and none of the file's subtitle tracks, so the
//! server picks the audio and draws the subtitle into the picture. The Player's lists
//! still offer them all, numbered as Direct Play numbers them: the file's own come
//! first, and mpv's (the sidecars it was given) follow.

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
            let by_index = indexed(&item.stream);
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

/// The copy of the track loaded apart, in the app's own folder.
pub(super) const LOADED_APART_FILE: &str = "conversion-subtitle.mks";

/// Writes the 1080p canvas into a `VobSub` track that declares none, so mpv places it
/// as it does in Direct Play. Its header is the text of an .idx file: the spaces in the
/// palette make room, so the file's length and element sizes still hold.
pub(super) fn declare_canvas(mks: &mut [u8]) {
    const PALETTE: &[u8] = b"palette: ";
    let Some(start) = mks.windows(PALETTE.len()).position(|at| at == PALETTE) else {
        return;
    };
    let line = &mut mks[start..];
    let Some(len) = line.iter().position(|byte| *byte == b'\n') else {
        return;
    };
    let colors = String::from_utf8_lossy(&line[PALETTE.len()..len]).replace(", ", ",");
    let sized = format!("size:1920x1080\npalette:{colors}");
    if sized.len() <= len {
        line[..len].fill(b' ');
        line[..sized.len()].copy_from_slice(sized.as_bytes());
    }
}

/// Whether list entry `id` is the track the player loaded apart. It was selected as it
/// was added and is listed as the file's own, so there is no mpv number to pick it by.
pub(super) fn is_loaded_apart(item: &PlaybackItem, id: Option<i64>) -> bool {
    let apart = item.loaded_apart();
    apart.is_some() && id.and_then(|id| burnable(item, id)) == apart
}

/// mpv's track list as the Player offers it.
pub(super) fn listed(item: &PlaybackItem, mut tracks: Vec<Track>) -> Vec<Track> {
    let Some(drawn) = item.stream.drawn else {
        return tracks;
    };
    // the track loaded apart is already listed, as the file's own
    if item.loaded_apart().is_some() {
        tracks.retain(|t| {
            !(t.external.as_deref()).is_some_and(|file| file.ends_with(LOADED_APART_FILE))
        });
    }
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
    let audio = item.audio_streams();
    if !audio.is_empty() && tracks.iter().any(|t| t.kind == TrackKind::Audio) {
        tracks.retain(|t| t.kind != TrackKind::Audio);
        tracks.extend((1..).zip(&audio).map(|(id, stream)| {
            let carried = item.stream.audio == Some(stream.index);
            track(TrackKind::Audio, id, stream, carried)
        }));
    }
    tracks
}

/// The stream index behind audio entry `id` of a conversion, which holds only one
/// track; `None` when mpv has the file's tracks and switches between them itself.
pub(super) fn server_audio(item: &PlaybackItem, id: i64) -> Option<i64> {
    item.stream.drawn?;
    let at = usize::try_from(id - 1).ok()?;
    item.audio_streams().get(at).map(|stream| stream.index)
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
    use super::{burn_in, burnable, declare_canvas, is_loaded_apart, listed, mpv_id, server_audio};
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
    fn a_conversion_lists_every_audio_track_and_marks_the_one_it_carries() {
        let mut item: PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Video", "Index": 0},
                {"Type": "Audio", "Index": 1, "Language": "eng", "DisplayTitle": "English"},
                {"Type": "Audio", "Index": 2, "Language": "fre", "DisplayTitle": "French"},
            ]}]
        }))
        .unwrap();
        item.stream.drawn = Some(None);
        item.stream.audio = Some(2);
        // the one track the conversion holds
        let carried = Track {
            id: 1,
            kind: TrackKind::Audio,
            label: "aac".into(),
            title: None,
            selected: true,
            secondary: false,
            lang: None,
            external: None,
            ff_index: Some(1),
        };
        let shown: Vec<_> = listed(&item, vec![carried])
            .into_iter()
            .map(|t| (t.id, t.label, t.selected))
            .collect();
        assert_eq!(
            shown,
            [(1, "English".into(), false), (2, "French".into(), true)]
        );
        assert_eq!(server_audio(&item, 1), Some(1));
        assert_eq!(server_audio(&item, 3), None);
        // nothing from mpv yet: nothing to stand in for
        assert!(listed(&item, Vec::new()).is_empty());

        // the file itself: mpv switches between its own tracks
        item.stream.drawn = None;
        assert_eq!(server_audio(&item, 1), None);
    }

    #[test]
    fn a_canvas_is_declared_without_moving_the_rest_of_the_file() {
        let header = b"..palette: 000000, 0000ff, 00ff00, ff0000, ffff00, ff00ff, 00ffff, ffffff, \
            808000, 8080ff, 800080, 80ff80, 008080, ff8080, 555555, aaaaaa\n..";
        let mut mks = header.to_vec();
        declare_canvas(&mut mks);
        assert_eq!(mks.len(), header.len());
        let text = String::from_utf8(mks).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("..size:1920x1080"));
        assert!(lines.next().unwrap().starts_with("palette:000000,0000ff,"));
        assert_eq!(lines.next(), Some(".."));

        // no room for it: left as it was
        let mut short = b"palette: 000000, 0000ff\n".to_vec();
        declare_canvas(&mut short);
        assert_eq!(short, b"palette: 000000, 0000ff\n");
    }

    #[test]
    fn only_vobsub_without_a_canvas_size_is_loaded_apart() {
        let film = |width: i32| -> PlaybackItem {
            serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Video", "Index": 0, "Width": width},
                {"Type": "Subtitle", "Index": 1, "Codec": "DVDSUB", "SupportsExternalStream": true},
                {"Type": "Subtitle", "Index": 2, "Codec": "PGSSUB", "SupportsExternalStream": true},
                {"Type": "Subtitle", "Index": 3, "Codec": "DVDSUB", "SupportsExternalStream": true,
                 "Width": 720, "Height": 480},
                {"Type": "Subtitle", "Index": 4, "Codec": "DVDSUB"},
            ]}]
            }))
            .unwrap()
        };
        let apart: Vec<_> = film(1920)
            .subtitle_streams()
            .iter()
            .filter(|s| s.loads_apart)
            .map(|s| s.index)
            .collect();
        assert_eq!(apart, [1]);

        // a DVD-sized picture: its canvas is not the 1080p one
        assert!(film(720).subtitle_streams().iter().all(|s| !s.loads_apart));
    }

    #[test]
    fn a_track_loaded_apart_is_listed_once_and_selected() {
        let mut item = item();
        item.stream.drawn = Some(Some(3));
        item.stream.loads_apart = true;
        let loaded = |id, url: &str| Track {
            id,
            kind: TrackKind::Subtitle,
            label: url.into(),
            title: None,
            selected: false,
            secondary: false,
            lang: None,
            external: Some(url.into()),
            ff_index: None,
        };
        let mpv = vec![
            loaded(1, "https://jf/Videos/m/m/Subtitles/0/Stream.srt"),
            loaded(2, "/data/tbis/conversion-subtitle.mks"),
        ];
        let shown: Vec<_> = listed(&item, mpv)
            .into_iter()
            .map(|t| (t.id, t.selected))
            .collect();
        assert_eq!(shown, [(1, false), (2, true), (3, false)]);
        assert_eq!(mpv_id(&item, Some(3)), Some(1));
        // picking it again must not turn it off for want of an mpv number
        assert!(is_loaded_apart(&item, Some(2)));
        assert!(!is_loaded_apart(&item, Some(1)));
        assert!(!is_loaded_apart(&item, None));
    }

    #[test]
    fn direct_play_keeps_mpvs_own_list_and_numbers() {
        let item = item();
        assert!(listed(&item, Vec::new()).is_empty());
        assert_eq!(mpv_id(&item, Some(2)), Some(2));
    }
}
