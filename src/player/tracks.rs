//! Audio and subtitle tracks: external subtitles, manual picks, and the remembered
//! picks applied once a load's track list is complete.

use gpui_kit::Context;

use crate::config::{LanguagePref, TrackKey, TrackPrefs};
use crate::jellyfin::{Api, Fetched, PlaybackItem, ServerStream, Stream, is_transient};
use crate::language::same_language;
use crate::mpv::{SubAdd, Track, TrackKind};
use crate::support_dir::app_support_dir;

use super::PlayerView;
use super::fetched::{copy, copy_name, declare_canvas};
use super::logged;
use super::subtitles::{self, Entry, Switch};

/// When remembered tracks may be applied for one load: once, after every external
/// subtitle it adds has settled (added or failed).
#[derive(Default)]
pub(super) struct SubtitleReadiness {
    /// External `sub-add`s sent; a repeat `FileLoaded` must not add them again.
    queued: bool,
    pending: usize,
    applied: bool,
}

impl SubtitleReadiness {
    /// Starts `count` additions; `false` when this load already queued its subtitles.
    fn begin(&mut self, count: usize) -> bool {
        if self.queued {
            return false;
        }
        self.queued = true;
        self.pending = count;
        true
    }

    fn settle(&mut self) {
        self.pending = self.pending.saturating_sub(1);
    }

    /// `expects_external`: the item has external subtitles. The embedded track list can
    /// arrive before they are even queued; applying then would pick from a list missing them.
    fn take_ready(&mut self, has_tracks: bool, expects_external: bool) -> bool {
        let waiting = self.pending > 0 || (!self.queued && expects_external);
        if !waiting && has_tracks && !self.applied {
            self.applied = true;
            true
        } else {
            false
        }
    }
}

/// A conversion's subtitle from the server. Its first extraction of a track can outlast
/// the network timeout; it finishes anyway and answers the next time, so what might
/// answer differently is asked twice more, and a refusal is not asked again.
async fn fetch_copy(api: &Api, url: &str) -> anyhow::Result<Vec<u8>> {
    let mut fetched = api.bytes(url).await;
    for _ in 0..2 {
        if !fetched.as_ref().is_err_and(is_transient) {
            break;
        }
        fetched = api.bytes(url).await;
    }
    fetched
}

impl PlayerView {
    pub(super) fn tracks_changed(&mut self, tracks: Vec<Track>, cx: &mut Context<Self>) {
        // the fetched track has arrived: selected only now, so one picked away from while
        // it loaded never takes over
        if let Some(sid) =
            (self.playback.fetching.as_ref()).and_then(|(index, _)| copy(&tracks, *index))
        {
            self.with_mpv("select_track", |mpv| {
                mpv.select_track(TrackKind::Subtitle, Some(sid))
            });
            self.playback.fetching = None;
        }
        self.playback.mpv_tracks = tracks;
        self.relist();
        self.apply_tracks_if_ready(cx);
    }

    fn relist(&mut self) {
        let tracks = self.playback.mpv_tracks.clone();
        self.playback.tracks = match &self.playback.item {
            Some(item) => {
                let fetching = self.playback.fetching.as_ref().map(|(index, _)| *index);
                subtitles::listed(item, tracks, fetching)
            }
            None => tracks,
        };
        self.playback.info_static = None;
    }

    /// Adds the item's external subtitles, once per load. `sub-add` before FILE_LOADED
    /// races the core opening the file (mpv has no current file to attach the track to
    /// yet), so this runs on FILE_LOADED; a repeat one must not double the track menu.
    pub(super) fn add_external_subtitles(&mut self, cx: &mut Context<Self>) {
        let (Some(item), Some(load)) = (&self.playback.item, self.playback.load) else {
            return;
        };
        if self.mpv.is_none() {
            return;
        }
        let subtitles = self.api.external_subtitles(item);
        if !self.playback.subtitle_readiness.begin(subtitles.len()) {
            return;
        }
        for sub in subtitles {
            let Some(mpv) = &self.mpv else {
                return;
            };
            let (select, purpose) = (sub.is_default, SubAdd::Sidecar);
            if let Err(err) =
                mpv.add_subtitle(&sub.url, &sub.title, &sub.lang, select, load, purpose)
            {
                logged::<(), _>("add_subtitle", Err(err));
                self.playback.subtitle_readiness.settle();
            }
        }
        self.apply_tracks_if_ready(cx);
    }

    /// Shows the conversion's subtitle `stream`, which the player loads itself: fetched
    /// once per load, then switched to like any of mpv's own.
    fn show_fetched(&mut self, stream: ServerStream, cx: &mut Context<Self>) {
        let index = stream.index;
        let (Some(mpv), Some(item), Some(load)) =
            (&self.mpv, &self.playback.item, self.playback.load)
        else {
            return;
        };
        if let Some(sid) = copy(&self.playback.mpv_tracks, index) {
            logged(
                "select_track",
                mpv.select_track(TrackKind::Subtitle, Some(sid)),
            );
            self.playback.fetching = None;
            return;
        }
        if (self.playback.fetching.as_ref()).is_some_and(|(at, _)| *at == index) {
            return;
        }
        let Some(format) = stream.fetched else {
            return;
        };
        // nothing shows while it comes
        logged("select_track", mpv.select_track(TrackKind::Subtitle, None));
        let url = self.api.subtitle_url(item, index, format.extension());
        self.playback.fetch_request += 1;
        let purpose = SubAdd::Fetched(self.playback.fetch_request);
        let api = self.api.clone();
        let task = cx.spawn(async move |this, cx| {
            let fetched = fetch_copy(&api, &url).await;
            let _ = this.update(cx, |this, cx| {
                let Some(mpv) = &this.mpv else {
                    return;
                };
                let file = app_support_dir().join(copy_name(index, format));
                let added = fetched
                    .map_err(|err| err.to_string())
                    .and_then(|mut bytes| {
                        if format
                            == (Fetched::VobSub {
                                declare_canvas: true,
                            })
                        {
                            declare_canvas(&mut bytes);
                        }
                        std::fs::write(&file, bytes).map_err(|err| err.to_string())
                    })
                    .and_then(|()| {
                        let file = file.to_string_lossy();
                        let lang = stream.lang.as_deref().unwrap_or_default();
                        mpv.add_subtitle(&file, &stream.title, lang, false, load, purpose)
                    });
                if let Err(err) = added {
                    this.subtitle_added(purpose, Err(err), cx);
                }
            });
        });
        self.playback.fetching = Some((index, task));
    }

    /// A subtitle pick under a bitrate cap, where the list is the file's description
    /// rather than mpv's tracks.
    fn select_converted_subtitle(&mut self, id: Option<i64>, cx: &mut Context<Self>) {
        let Some(item) = &self.playback.item else {
            return;
        };
        let switch = subtitles::switch(item, id);
        // before any reload, which draws what is remembered
        self.remember_track(TrackKind::Subtitle, id);
        match switch {
            Switch::Reload => return self.reload_current(cx),
            Switch::Fetch(stream) => self.show_fetched(stream, cx),
            Switch::Select(sid) => {
                self.playback.fetching = None;
                self.with_mpv("select_track", |mpv| {
                    mpv.select_track(TrackKind::Subtitle, sid)
                });
            }
        }
        self.relist();
    }

    pub(super) fn subtitle_added(
        &mut self,
        purpose: SubAdd,
        result: Result<(), String>,
        cx: &mut Context<Self>,
    ) {
        if let Err(err) = &result {
            crate::log::write(&format!("external subtitle addition failed: {err}"));
        }
        match purpose {
            SubAdd::Sidecar => {
                self.playback.subtitle_readiness.settle();
                self.apply_tracks_if_ready(cx);
            }
            // nothing is coming: stop showing it as picked, unless the pick has moved on
            SubAdd::Fetched(request) => {
                if result.is_err()
                    && request == self.playback.fetch_request
                    && self.playback.fetching.take().is_some()
                {
                    self.relist();
                    self.flash("Couldn't load that subtitle".into(), cx);
                }
            }
        }
    }

    fn apply_tracks_if_ready(&mut self, cx: &mut Context<Self>) {
        let expects_external = (self.playback.item.as_ref())
            .is_some_and(|item| !self.api.external_subtitles(item).is_empty());
        if self
            .playback
            .subtitle_readiness
            .take_ready(!self.playback.tracks.is_empty(), expects_external)
        {
            self.apply_remembered_tracks(cx);
        }
    }

    pub(super) fn select_track(
        &mut self,
        kind: TrackKind,
        id: Option<i64>,
        cx: &mut Context<Self>,
    ) {
        let Some(mpv) = &self.mpv else {
            return;
        };
        if kind == TrackKind::Audio
            && let Some(item) = &self.playback.item
            && let Some(stream) = id.and_then(|id| subtitles::server_audio(item, id))
        {
            // a conversion holds one audio track: another one needs a new stream
            let carried = item.stream.audio == Some(stream);
            self.remember_track(kind, id);
            if !carried {
                self.reload_current(cx);
            }
            return;
        }
        if kind == TrackKind::Subtitle
            && (self.playback.item.as_ref()).is_some_and(|item| item.stream.drawn.is_some())
        {
            self.select_converted_subtitle(id, cx);
            return;
        }
        let result = mpv.select_track(kind, id);
        let changed = result.is_ok();
        logged("select_track", result);
        if changed {
            self.remember_track(kind, id);
        }
    }

    /// Only mpv's own tracks: one the server draws cannot also be a second subtitle.
    pub(super) fn select_secondary_subtitle(&mut self, id: Option<i64>) {
        let Some(item) = self.playback.item.clone() else {
            return;
        };
        let key = id.and_then(|id| self.track_key(TrackKind::Subtitle, id));
        let mpv_id = subtitles::mpv_id(&item, id);
        if id.is_some() && (key.is_none() || mpv_id.is_none()) {
            return;
        }
        let Some(result) = self
            .mpv
            .as_ref()
            .map(|mpv| mpv.select_secondary_subtitle(mpv_id))
        else {
            return;
        };
        if result.is_ok() {
            self.track_prefs
                .memory
                .entry(item.id.clone())
                .or_default()
                .secondary_key = key;
        }
        logged("select_secondary_subtitle", result);
    }

    fn track_key(&self, kind: TrackKind, id: i64) -> Option<TrackKey> {
        let item = self.playback.item.as_ref()?;
        let track = self
            .playback
            .tracks
            .iter()
            .find(|track| track.kind == kind && track.id == id)?;
        Some(track_key(
            track,
            &self.playback.tracks,
            indexed(&item.stream),
        ))
    }

    fn remembered_id(&self, kind: TrackKind, key: &TrackKey) -> Option<i64> {
        let stream = &self.playback.item.as_ref()?.stream;
        find_track(&self.playback.tracks, kind, key, indexed(stream))
    }

    /// Records a manual track pick: this exact item's choice, plus (audio always;
    /// subtitle only when turning one on) the language -- scoped to the Series for an
    /// Episode so it can't drag a pick into an unrelated show, else the app-wide
    /// default (a Movie has no series to scope to). Not called for the automatic apply
    /// below -- that would just write back what it read.
    fn remember_track(&mut self, kind: TrackKind, id: Option<i64>) {
        let Some(item) = self.playback.item.clone() else {
            return;
        };
        let key = id.and_then(|id| self.track_key(kind, id));
        if id.is_some() && key.is_none() {
            return;
        }
        let lang = key.as_ref().and_then(|key| key.lang.clone());
        let entry = self.track_prefs.memory.entry(item.id.clone()).or_default();
        match kind {
            TrackKind::Audio => {
                entry.audio = None;
                entry.audio_key = key;
            }
            TrackKind::Subtitle => {
                entry.subtitle = None;
                entry.subtitle_key = key;
                entry.subtitle_off = id.is_none();
            }
        }

        let pref = match &item.series_id {
            Some(series_id) => self
                .track_prefs
                .series
                .entry(series_id.clone())
                .or_default(),
            None => &mut self.track_prefs.global,
        };
        match kind {
            TrackKind::Audio => {
                if let Some(lang) = lang {
                    pref.audio_lang = Some(lang);
                }
            }
            TrackKind::Subtitle => {
                pref.subtitles_enabled = Some(id.is_some());
                if let Some(lang) = lang {
                    pref.subtitle_lang = Some(lang);
                }
            }
        }
    }

    /// Applies this item's exact remembered pick if there is one, else a language:
    /// this Series' own pick, then Settings' preference, then the app-wide last pick
    /// (a Movie, or a Series never configured, skips the first). Matches mpv's own
    /// current selection otherwise, i.e. does nothing.
    fn apply_remembered_tracks(&mut self, cx: &mut Context<Self>) {
        let Some(item) = self.playback.item.clone() else {
            return;
        };
        let remembered = self.track_prefs.memory.get(&item.id);
        let Some(mpv) = self.mpv.as_ref() else {
            return;
        };
        let audio = wanted_audio(
            &self.playback.tracks,
            &item,
            &self.track_prefs,
            &self.language,
        );
        // a conversion already holds the audio that was asked for
        if let Some(id) = audio.filter(|id| subtitles::server_audio(&item, *id).is_none()) {
            logged("select_track", mpv.select_track(TrackKind::Audio, Some(id)));
        }

        let wanted = subtitles::wanted(
            &self.playback.tracks,
            &item,
            &self.track_prefs,
            &self.language,
        );
        // with no opinion, a conversion shows the server's default, as Direct Play does
        let primary = wanted
            .or_else(|| subtitles::default_entry(&item).map(Some))
            // a track drawn into the picture leaves mpv none to add over it
            .or(item.stream.drawn.flatten().map(|_| None));
        let fetched = match (primary.flatten()).and_then(|id| subtitles::entry(&item, id)) {
            Some(Entry::Fetched(stream)) => Some(stream),
            _ => None,
        };
        if let Some(id) = primary.filter(|_| fetched.is_none()) {
            let id = subtitles::mpv_id(&item, id);
            logged("select_track", mpv.select_track(TrackKind::Subtitle, id));
        }
        // after the last use of `remembered` and `mpv`
        let secondary_key = remembered.and_then(|r| r.secondary_key.clone());
        if let Some(key) = secondary_key.as_ref() {
            let primary = primary.unwrap_or_else(|| {
                self.playback
                    .tracks
                    .iter()
                    .find(|track| track.kind == TrackKind::Subtitle && track.selected)
                    .map(|track| track.id)
            });
            let secondary = self
                .remembered_id(TrackKind::Subtitle, key)
                .filter(|id| Some(*id) != primary);
            logged(
                "select_secondary_subtitle",
                mpv.select_secondary_subtitle(subtitles::mpv_id(&item, secondary)),
            );
        }
        if let Some(stream) = fetched {
            self.show_fetched(stream, cx);
            self.relist();
        }
    }

    pub(super) fn toggle_subtitle(&mut self, cx: &mut Context<Self>) {
        let tracks: Vec<&Track> = self
            .playback
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Subtitle)
            .collect();
        if let Some(selected) = tracks.iter().find(|t| t.selected) {
            let key = self.track_key(TrackKind::Subtitle, selected.id);
            // read first: turning off a drawn track reloads the item
            let item_id = self.playback.item.as_ref().map(|item| item.id.clone());
            self.select_track(TrackKind::Subtitle, None, cx);
            if let Some(item_id) = item_id
                && let Some(choice) = self.track_prefs.memory.get_mut(&item_id)
                && choice.subtitle_off
            {
                choice.subtitle_key = key;
            }
        } else {
            let remembered = self
                .playback
                .item
                .as_ref()
                .and_then(|item| self.track_prefs.memory.get(&item.id))
                .and_then(|choice| choice.subtitle_key.as_ref());
            let id = match remembered {
                Some(key) => self.remembered_id(TrackKind::Subtitle, key),
                None => tracks.first().map(|t| t.id),
            };
            if let Some(id) = id {
                self.select_track(TrackKind::Subtitle, Some(id), cx);
            }
        }
    }

    /// Selects the next track of `kind`, wrapping. Subtitle also cycles through "off".
    pub(super) fn cycle_track(&mut self, kind: TrackKind, cx: &mut Context<Self>) {
        let tracks: Vec<&Track> = self
            .playback
            .tracks
            .iter()
            .filter(|t| t.kind == kind)
            .collect();
        if tracks.is_empty() {
            return;
        }
        let current = tracks.iter().position(|t| t.selected);
        let id = match kind {
            TrackKind::Subtitle => {
                let next = current.map_or(0, |i| i + 1);
                tracks.get(next).map(|t| t.id)
            }
            TrackKind::Audio => {
                let next = current.map_or(0, |i| (i + 1) % tracks.len());
                Some(tracks[next].id)
            }
        };
        self.select_track(kind, id, cx);
    }
}

/// The audio this item's remembered pick, else a language preference, asks for; `None`
/// leaves what is playing. The language comes from this Series' own pick, then
/// Settings, then the app-wide last pick.
fn wanted_audio(
    tracks: &[Track],
    item: &PlaybackItem,
    prefs: &TrackPrefs,
    preferred: &LanguagePref,
) -> Option<i64> {
    if let Some(key) = (prefs.memory.get(&item.id)).and_then(|c| c.audio_key.as_ref()) {
        let by_index = indexed(&item.stream);
        return find_track(tracks, TrackKind::Audio, key, by_index);
    }
    let series = (item.series_id.as_ref()).and_then(|id| prefs.series.get(id));
    let lang = series
        .and_then(|p| p.audio_lang.as_deref())
        .or(preferred.audio_lang.as_deref())
        .or(prefs.global.audio_lang.as_deref());
    track_by_lang(tracks, TrackKind::Audio, lang)
}

/// The stream index of the audio a conversion should carry; `None` for the server's
/// default.
pub(super) fn converted_audio(
    item: &PlaybackItem,
    prefs: &TrackPrefs,
    preferred: &LanguagePref,
) -> Option<i64> {
    let streams = item.audio_streams();
    let tracks: Vec<Track> = (1..)
        .zip(&streams)
        .map(|(id, stream)| subtitles::track(TrackKind::Audio, id, stream, false))
        .collect();
    let id = wanted_audio(&tracks, item, prefs, preferred)?;
    let at = usize::try_from(id - 1).ok()?;
    streams.get(at).map(|stream| stream.index)
}

/// Whether the listed stream indexes are the file's own: the unchanged file, or a
/// conversion's lists, which are read from the file's description.
pub(super) fn indexed(stream: &Stream) -> bool {
    stream.route.uses_source_indexes() || stream.drawn.is_some()
}

pub(super) fn track_by_lang(tracks: &[Track], kind: TrackKind, lang: Option<&str>) -> Option<i64> {
    let lang = lang?;
    tracks
        .iter()
        .find(|t| t.kind == kind && t.lang.as_deref().is_some_and(|l| same_language(l, lang)))
        .map(|t| t.id)
}

/// Two tracks' language tags, either of which may be missing.
fn same_tag(a: Option<&str>, b: Option<&str>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => same_language(a, b),
        (a, b) => a == b,
    }
}

fn track_key(track: &Track, tracks: &[Track], source_indexes: bool) -> TrackKey {
    let unique_title = track.title.as_ref().filter(|_| {
        !tracks.iter().any(|other| {
            other.id != track.id
                && other.kind == track.kind
                && other.external.is_some() == track.external.is_some()
                && other.title == track.title
                && same_tag(other.lang.as_deref(), track.lang.as_deref())
        })
    });
    TrackKey {
        source_index: if source_indexes { track.ff_index } else { None },
        title: unique_title.cloned(),
        lang: track.lang.clone(),
        external: track.external.is_some(),
    }
}

pub(super) fn find_track(
    tracks: &[Track],
    kind: TrackKind,
    key: &TrackKey,
    source_indexes: bool,
) -> Option<i64> {
    let mut matches = tracks.iter().filter(|track| {
        if track.kind != kind || track.external.is_some() != key.external {
            return false;
        }
        if source_indexes && let Some(index) = key.source_index {
            return track.ff_index == Some(index);
        }
        // Language alone cannot distinguish commentary, forced or alternate tracks.
        key.title.is_some()
            && track.title == key.title
            && same_tag(track.lang.as_deref(), key.lang.as_deref())
    });
    let id = matches.next()?.id;
    matches.next().is_none().then_some(id)
}

#[cfg(test)]
mod tests {
    use super::fetch_copy;
    use super::{SubtitleReadiness, converted_audio, find_track, track_key};
    use crate::config::{LanguagePref, TrackChoice, TrackKey, TrackPrefs};
    use crate::jellyfin::tests::{api_for, scripted_server};
    use crate::mpv::{FileEvent, MpvEvent, SubAdd, Track, TrackKind};

    fn audio(id: i64, index: i64, title: Option<&str>) -> Track {
        Track {
            id,
            kind: TrackKind::Audio,
            label: String::new(),
            title: title.map(str::to_owned),
            selected: false,
            secondary: false,
            lang: Some("eng".into()),
            external: None,
            ff_index: Some(index),
        }
    }

    #[test]
    fn a_conversion_carries_the_picked_audio_else_the_preferred_language() {
        // the subtitle file is numbered first, so the server is one ahead of mpv
        let item = serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Subtitle", "Index": 0, "IsExternal": true},
                {"Type": "Video", "Index": 1},
                {"Type": "Audio", "Index": 2, "Language": "eng", "IsDefault": true},
                {"Type": "Audio", "Index": 3, "Language": "fre"},
            ]}]
        }))
        .unwrap();
        let french = LanguagePref {
            audio_lang: Some("fra".into()),
            ..Default::default()
        };
        let none = TrackPrefs::default();
        assert_eq!(
            converted_audio(&item, &none, &LanguagePref::default()),
            None
        );
        assert_eq!(converted_audio(&item, &none, &french), Some(3));

        // a pick of mpv's stream 1, the English track, outranks the preference
        let mut picked = TrackPrefs::default();
        let choice = TrackChoice {
            audio_key: Some(TrackKey {
                source_index: Some(1),
                title: None,
                lang: Some("eng".into()),
                external: false,
            }),
            ..Default::default()
        };
        picked.memory.insert("m".into(), choice);
        assert_eq!(converted_audio(&item, &picked, &french), Some(2));
    }

    #[test]
    fn remembered_track_resolves_new_ids_without_reusing_remux_indexes() {
        let original = audio(2, 3, Some("Commentary"));
        let key = track_key(&original, std::slice::from_ref(&original), true);
        let remux = [audio(2, 3, Some("Main")), audio(1, 0, Some("Commentary"))];
        assert_eq!(find_track(&remux, TrackKind::Audio, &key, false), Some(1));
        assert_eq!(find_track(&remux[..1], TrackKind::Audio, &key, false), None);
        let direct = [audio(1, 3, Some("Commentary")), audio(2, 1, Some("Main"))];
        assert_eq!(find_track(&direct, TrackKind::Audio, &key, true), Some(1));
    }

    #[test]
    fn exact_track_memory_does_not_guess_from_language_or_duplicate_metadata() {
        let source = [audio(1, 3, Some("Commentary"))];
        let key = track_key(&source[0], &source, true);
        let ambiguous = [
            audio(1, 0, Some("Commentary")),
            audio(2, 1, Some("Commentary")),
        ];
        assert_eq!(find_track(&ambiguous, TrackKind::Audio, &key, false), None);
        let key = track_key(&ambiguous[0], &ambiguous, true);
        assert_eq!(find_track(&source, TrackKind::Audio, &key, false), None);
        let unlabelled = audio(1, 3, None);
        let key = track_key(&unlabelled, std::slice::from_ref(&unlabelled), true);
        assert_eq!(
            find_track(
                std::slice::from_ref(&unlabelled),
                TrackKind::Audio,
                &key,
                false
            ),
            None
        );
        assert_eq!(
            find_track(&[unlabelled], TrackKind::Audio, &key, true),
            Some(1)
        );
    }

    #[test]
    fn selection_waits_until_all_subtitle_additions_settle() {
        let mut readiness = SubtitleReadiness::default();
        assert!(readiness.begin(2));
        assert!(!readiness.take_ready(true, true));
        readiness.settle();
        assert!(!readiness.take_ready(true, true));
        readiness.settle();
        assert!(readiness.take_ready(true, true));
        assert!(!readiness.take_ready(true, true));
    }

    #[test]
    fn failed_additions_settle_and_no_additions_do_not_wait() {
        let mut readiness = SubtitleReadiness::default();
        assert!(readiness.begin(1));
        readiness.settle();
        assert!(readiness.take_ready(true, true));

        readiness = SubtitleReadiness::default();
        assert!(readiness.begin(0));
        assert!(readiness.take_ready(true, false));
    }

    #[test]
    fn track_lists_before_external_subtitles_are_queued_do_not_apply() {
        let mut readiness = SubtitleReadiness::default();
        // embedded tracks land before FileLoaded queues the external ones
        assert!(!readiness.take_ready(true, true));
        assert!(readiness.begin(1));
        // tracks change while the download is still in flight
        assert!(!readiness.take_ready(true, true));
        readiness.settle();
        assert!(readiness.take_ready(true, true));
    }

    #[test]
    fn without_external_subtitles_the_first_track_list_applies() {
        let mut readiness = SubtitleReadiness::default();
        assert!(!readiness.take_ready(false, false));
        assert!(readiness.take_ready(true, false));
    }

    #[test]
    fn a_repeat_file_loaded_queues_nothing_and_keeps_the_count() {
        let mut readiness = SubtitleReadiness::default();
        assert!(readiness.begin(2));
        readiness.settle();
        assert!(!readiness.begin(2));
        assert!(!readiness.take_ready(true, true));
        readiness.settle();
        assert!(readiness.take_ready(true, true));
    }

    #[test]
    fn completions_beyond_the_count_do_not_reapply() {
        let mut readiness = SubtitleReadiness::default();
        assert!(readiness.begin(1));
        readiness.settle();
        assert!(readiness.take_ready(true, true));
        readiness.settle();
        assert!(!readiness.take_ready(true, true));
    }

    #[test]
    fn a_superseded_load_cannot_settle_the_current_one() {
        // Episode switch and bitrate reload start a fresh `Playback` with a new load id;
        // the old load's replies are dropped before they reach its readiness
        let late = MpvEvent::File {
            load: 1,
            event: FileEvent::SubtitleAdded(SubAdd::Sidecar, Ok(())),
        };
        assert!(!late.is_current(Some(2)));
        let failed = MpvEvent::File {
            load: 1,
            event: FileEvent::SubtitleAdded(SubAdd::Sidecar, Err("404".into())),
        };
        assert!(!failed.is_current(Some(2)));
    }

    #[test]
    fn only_what_might_answer_differently_is_asked_again() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicUsize, Ordering};

        for (statuses, asked, ok) in [
            (vec![401], 1, false),
            (vec![404], 1, false),
            (vec![500, 200], 2, true),
            (vec![500, 500, 500], 3, false),
        ] {
            let count = Arc::new(AtomicUsize::new(0));
            let (seen, answers) = (count.clone(), statuses.clone());
            let server = scripted_server(move |_| {
                let at = seen.fetch_add(1, Ordering::SeqCst);
                (answers.get(at).copied().unwrap_or(200), "cue".into())
            });
            let url = format!("{server}/subtitle.srt");
            let result = futures::executor::block_on(fetch_copy(&api_for(&server).0, &url));
            assert_eq!(result.is_ok(), ok, "{statuses:?}");
            assert_eq!(count.load(Ordering::SeqCst), asked, "{statuses:?}");
        }
    }
}
