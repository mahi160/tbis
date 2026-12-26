//! Which subtitle a load should show, and the track list of a capped conversion.
//!
//! A conversion carries one audio track and none of the file's subtitle tracks, so the
//! server picks the audio, and a subtitle is either fetched by the player and loaded
//! over the picture or, where only the server can render it, drawn into it. The
//! Player's lists still offer them all, numbered as Direct Play numbers them: the
//! file's own come first, and mpv's (the sidecars it was given) follow.

use crate::config::{LanguagePref, TrackPrefs};

use crate::jellyfin::{PlaybackItem, ServerStream};
use crate::mpv::{Track, TrackKind};

use super::fetched::copy_index;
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
        .or(prefs.global.subtitles_enabled)?;
    if !enabled {
        return Some(None);
    }
    // language from the same scope that decided subtitles are on
    let lang = series
        .and_then(|p| p.subtitle_lang.as_deref())
        .or_else(|| {
            preferred
                .subtitles_enabled
                .and(preferred.subtitle_lang.as_deref())
        })
        .or(prefs.global.subtitle_lang.as_deref());
    track_by_lang(tracks, TrackKind::Subtitle, lang).map(Some)
}

/// The stream index to have drawn into a conversion: the wanted track, else the
/// server's default, when only the server can show it.
pub(super) fn burn_in(
    item: &PlaybackItem,
    prefs: &TrackPrefs,
    preferred: &LanguagePref,
) -> Option<i64> {
    let tracks: Vec<Track> = (1..)
        .zip(&item.subtitle_streams())
        .map(|(id, stream)| track(TrackKind::Subtitle, id, stream, false))
        .collect();
    let id = match wanted(&tracks, item, prefs, preferred) {
        Some(id) => id,
        None => default_entry(item),
    };
    own(item, id?)
        .filter(|s| s.fetched.is_none())
        .map(|s| s.index)
}

/// The list entry of the subtitle the server would pick.
pub(super) fn default_entry(item: &PlaybackItem) -> Option<i64> {
    let default = item.default_subtitle_index()?;
    let at = item
        .subtitle_streams()
        .iter()
        .position(|s| s.index == default && !s.external)?;
    Some(at as i64 + 1)
}

/// The stream behind list entry `id`, if it is one inside the file.
pub(super) fn own(item: &PlaybackItem, id: i64) -> Option<ServerStream> {
    let at = usize::try_from(id - 1).ok()?;
    let stream = item.subtitle_streams().into_iter().nth(at)?;
    (!stream.external).then_some(stream)
}

/// What a subtitle list entry stands for.
pub(super) enum Entry {
    /// One of mpv's own tracks, by `sid`: every entry outside a conversion, a sidecar
    /// within one.
    Mpv(i64),
    /// One of the file's, left out of a conversion, which the player loads itself.
    Fetched(ServerStream),
    /// One of the file's that only the server can show, drawn into a conversion's
    /// picture: its stream index.
    Drawn(i64),
}

pub(super) fn entry(item: &PlaybackItem, id: i64) -> Option<Entry> {
    let offset = drawn_by_server(item);
    if id > offset {
        return Some(Entry::Mpv(id - offset));
    }
    let stream = own(item, id)?;
    Some(match stream.fetched {
        Some(_) => Entry::Fetched(stream),
        None => Entry::Drawn(stream.index),
    })
}

/// What it takes to show a list entry in a conversion already playing.
pub(super) enum Switch {
    /// A new stream: what the server draws into the picture has to change.
    Reload,
    Fetch(ServerStream),
    /// Have mpv show this track of its own, or none.
    Select(Option<i64>),
}

/// `id: None` turns subtitles off.
pub(super) fn switch(item: &PlaybackItem, id: Option<i64>) -> Switch {
    let entry = id.and_then(|id| entry(item, id));
    let draw = match &entry {
        Some(Entry::Drawn(index)) => Some(*index),
        _ => None,
    };
    if draw != item.stream.drawn.flatten() {
        return Switch::Reload;
    }
    match entry {
        Some(Entry::Fetched(stream)) => Switch::Fetch(stream),
        Some(Entry::Mpv(sid)) => Switch::Select(Some(sid)),
        Some(Entry::Drawn(_)) | None => Switch::Select(None),
    }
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
    match entry(item, id?)? {
        Entry::Mpv(sid) => Some(sid),
        Entry::Fetched(_) | Entry::Drawn(_) => None,
    }
}

/// mpv's track list as the Player offers it. `fetching` is the stream index of a track
/// on its way, listed as picked already.
pub(super) fn listed(
    item: &PlaybackItem,
    mut tracks: Vec<Track>,
    fetching: Option<i64>,
) -> Vec<Track> {
    let Some(drawn) = item.stream.drawn else {
        return tracks;
    };
    // fetched copies are listed as the file's own tracks they are
    let showing = (tracks.iter())
        .find(|t| t.selected && t.kind == TrackKind::Subtitle)
        .and_then(|t| t.external.as_deref().and_then(copy_index));
    tracks.retain(|t| t.external.as_deref().and_then(copy_index).is_none());
    let offset = drawn_by_server(item);
    for t in &mut tracks {
        if t.kind == TrackKind::Subtitle {
            t.id += offset;
        }
    }
    let selected = [drawn, fetching, showing];
    let own = (1..)
        .zip(item.subtitle_streams())
        .filter(|(_, s)| !s.external)
        .map(|(id, stream)| {
            let on = selected.contains(&Some(stream.index));
            track(TrackKind::Subtitle, id, &stream, on)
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
    use super::{Switch, burn_in, default_entry, listed, mpv_id, own, server_audio, switch};
    use crate::config::{LanguagePref, TrackChoice, TrackKey, TrackPrefs};
    use crate::jellyfin::Fetched;
    use crate::jellyfin::PlaybackItem;
    use crate::mpv::{Track, TrackKind};
    use crate::player::fetched::{copy, copy_name};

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
    fn an_off_preference_is_never_replaced_by_the_server_default() {
        let mut item = item();
        item.series_id = Some("s".into());
        let lang = |enabled: Option<bool>| LanguagePref {
            audio_lang: None,
            subtitle_lang: enabled.map(|_| "ara".into()),
            subtitles_enabled: enabled,
        };
        let scoped = |series: Option<bool>, learned: Option<bool>| TrackPrefs {
            series: [("s".into(), lang(series))].into(),
            global: lang(learned),
            ..Default::default()
        };
        let burn =
            |prefs: &TrackPrefs, preferred: Option<bool>| burn_in(&item, prefs, &lang(preferred));
        // series, then Settings, then the last pick: off at any of them draws nothing
        assert_eq!(burn(&scoped(Some(false), Some(true)), Some(true)), None);
        assert_eq!(burn(&scoped(None, Some(true)), Some(false)), None);
        assert_eq!(burn(&scoped(None, Some(false)), None), None);
        // a wider scope's off loses to a narrower on
        assert_eq!(burn(&scoped(Some(true), Some(false)), Some(false)), Some(3));
        // no opinion anywhere leaves it to the server
        assert_eq!(burn(&TrackPrefs::default(), None), Some(2));
        // this item's own pick beats every off
        let mut exact = picked(Some(2), "ara", false);
        exact.global = lang(Some(false));
        assert_eq!(burn(&exact, Some(false)), Some(3));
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
    fn a_pick_in_a_conversion_restarts_it_only_when_the_picture_must_change() {
        // a sidecar, then a text track the player can load and a picture only the server can
        let mut item: PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Subtitle", "Index": 0, "IsExternal": true},
                {"Type": "Video", "Index": 1},
                {"Type": "Subtitle", "Index": 2, "Codec": "subrip",
                 "IsTextSubtitleStream": true, "SupportsExternalStream": true},
                {"Type": "Subtitle", "Index": 3, "Codec": "PGSSUB",
                 "SupportsExternalStream": true},
            ]}]
        }))
        .unwrap();
        let outcome = |item: &PlaybackItem, id| match switch(item, id) {
            Switch::Reload => "reload".to_string(),
            Switch::Fetch(stream) => format!("fetch {}", stream.index),
            Switch::Select(sid) => format!("select {sid:?}"),
        };
        let (text, picture, sidecar) = (Some(1), Some(2), Some(3));

        item.stream.drawn = Some(None);
        assert_eq!(outcome(&item, text), "fetch 2");
        assert_eq!(outcome(&item, picture), "reload");
        assert_eq!(outcome(&item, sidecar), "select Some(1)");
        assert_eq!(outcome(&item, None), "select None");

        // with the picture track drawn in, anything else needs it gone
        item.stream.drawn = Some(Some(3));
        assert_eq!(outcome(&item, picture), "select None");
        assert_eq!(outcome(&item, text), "reload");
        assert_eq!(outcome(&item, sidecar), "reload");
        assert_eq!(outcome(&item, None), "reload");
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
        let tracks = listed(&item, vec![sidecar], None);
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
        assert_eq!(own(&item, 2).map(|s| s.index), Some(3));
        assert!(own(&item, 3).is_none());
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
        let shown: Vec<_> = listed(&item, vec![carried], None)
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
        assert!(listed(&item, Vec::new(), None).is_empty());

        // the file itself: mpv switches between its own tracks
        item.stream.drawn = None;
        assert_eq!(server_audio(&item, 1), None);
    }

    /// A film `width` wide with one of each kind of embedded subtitle.
    fn film(width: i32, fonts: bool) -> PlaybackItem {
        let attached: &[_] = if fonts {
            &["application/x-truetype-font"]
        } else {
            &["image/jpeg"]
        };
        let attached: Vec<_> = attached
            .iter()
            .map(|mime| serde_json::json!({ "MimeType": mime }))
            .collect();
        let sub = |index: i64, codec: &str, text: bool| {
            serde_json::json!({"Type": "Subtitle", "Index": index, "Codec": codec,
                "IsTextSubtitleStream": text, "SupportsExternalStream": true})
        };
        let mut sized = sub(4, "dvdsub", false);
        sized["Width"] = 720.into();
        serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "DefaultSubtitleStreamIndex": 1,
                "MediaAttachments": attached,
                "MediaStreams": [
                    {"Type": "Video", "Index": 0, "Width": width},
                    sub(1, "subrip", true),
                    sub(2, "ass", true),
                    sub(3, "DVDSUB", false),
                    sized,
                    sub(5, "PGSSUB", false),
                    {"Type": "Subtitle", "Index": 6, "Codec": "subrip",
                        "IsTextSubtitleStream": true},
                ]}]
        }))
        .unwrap()
    }

    #[test]
    fn the_player_loads_what_it_can_render_as_well_as_the_server() {
        let formats = |width, fonts| -> Vec<Option<Fetched>> {
            (film(width, fonts).subtitle_streams().iter())
                .map(|s| s.fetched)
                .collect()
        };
        let canvas = |declare_canvas| Some(Fetched::VobSub { declare_canvas });
        // text, styled, unsized and sized VobSub, PGS, one the server will not serve
        assert_eq!(
            formats(1920, false),
            [
                Some(Fetched::Srt),
                Some(Fetched::Ass),
                canvas(true),
                canvas(false),
                None,
                None
            ]
        );
        // attached fonts stay in the file, and an SD picture has no known canvas
        assert_eq!(
            formats(720, true),
            [Some(Fetched::Srt), None, None, canvas(false), None, None]
        );
    }

    #[test]
    fn the_server_draws_only_what_the_player_cannot_load() {
        let item = film(1920, true);
        let none = LanguagePref::default();
        let mut prefs = TrackPrefs::default();
        // the server's default is text, so nothing is drawn and the player loads it
        assert_eq!(default_entry(&item), Some(1));
        assert_eq!(burn_in(&item, &prefs, &none), None);
        for (index, drawn) in [(3, None), (2, Some(2)), (5, Some(5))] {
            prefs = picked(Some(index), "eng", false);
            assert_eq!(burn_in(&item, &prefs, &none), drawn);
        }
    }

    #[test]
    fn a_fetched_track_is_listed_once_as_the_files_own() {
        let mut item = film(1920, false);
        item.stream.drawn = Some(None);
        let added = |id, external: String, selected| Track {
            id,
            kind: TrackKind::Subtitle,
            label: "copy".into(),
            title: None,
            selected,
            secondary: false,
            lang: None,
            external: Some(external),
            ff_index: None,
        };
        let name = copy_name(
            3,
            Fetched::VobSub {
                declare_canvas: true,
            },
        );
        let mpv = vec![
            added(
                1,
                "https://jf/Videos/m/m/Subtitles/0/Stream.srt".into(),
                false,
            ),
            added(2, format!("/data/tbis/{name}"), true),
        ];
        let selected = |mpv: &[Track], fetching| -> Vec<i64> {
            (listed(&item, mpv.to_vec(), fetching).iter())
                .filter(|t| t.selected)
                .map(|t| t.id)
                .collect()
        };
        assert_eq!(listed(&item, mpv.clone(), None).len(), 7);
        assert_eq!(selected(&mpv, None), [3]);
        assert_eq!(copy(&mpv, 3), Some(2));
        assert_eq!(copy(&mpv, 1), None);
        // one on its way is shown as picked
        assert_eq!(selected(&mpv[..1], Some(1)), [1]);
    }

    #[test]
    fn direct_play_keeps_mpvs_own_list_and_numbers() {
        let item = item();
        assert!(listed(&item, Vec::new(), None).is_empty());
        assert_eq!(mpv_id(&item, Some(2)), Some(2));
    }
}
