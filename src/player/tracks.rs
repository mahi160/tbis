//! Audio and subtitle tracks: external subtitles, manual picks, and the remembered
//! picks applied once a load's track list is complete.

use crate::config::TrackKey;
use crate::mpv::{Track, TrackKind};

use super::PlayerView;
use super::logged;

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

impl PlayerView {
    pub(super) fn tracks_changed(&mut self, tracks: Vec<Track>) {
        self.playback.tracks = tracks;
        self.playback.info_static = None;
        self.apply_tracks_if_ready();
    }

    /// Adds the item's external subtitles, once per load. `sub-add` before FILE_LOADED
    /// races the core opening the file (mpv has no current file to attach the track to
    /// yet), so this runs on FILE_LOADED; a repeat one must not double the track menu.
    pub(super) fn add_external_subtitles(&mut self) {
        let (Some(mpv), Some(item), Some(load)) =
            (&self.mpv, &self.playback.item, self.playback.load)
        else {
            return;
        };
        let subtitles = self.api.external_subtitles(item);
        if !self.playback.subtitle_readiness.begin(subtitles.len()) {
            return;
        }
        for sub in subtitles {
            if let Err(err) =
                mpv.add_subtitle(&sub.url, &sub.title, &sub.lang, sub.is_default, load)
            {
                crate::log::write(&format!("external subtitle addition failed: {err}"));
                self.playback.subtitle_readiness.settle();
            }
        }
        self.apply_tracks_if_ready();
    }

    pub(super) fn subtitle_added(&mut self, result: Result<(), String>) {
        if let Err(err) = result {
            crate::log::write(&format!("external subtitle addition failed: {err}"));
        }
        self.playback.subtitle_readiness.settle();
        self.apply_tracks_if_ready();
    }

    fn apply_tracks_if_ready(&mut self) {
        let expects_external = (self.playback.item.as_ref())
            .is_some_and(|item| !self.api.external_subtitles(item).is_empty());
        if self
            .playback
            .subtitle_readiness
            .take_ready(!self.playback.tracks.is_empty(), expects_external)
        {
            self.apply_remembered_tracks();
        }
    }

    pub(super) fn select_track(&mut self, kind: TrackKind, id: Option<i64>) {
        let Some(result) = self.mpv.as_ref().map(|mpv| mpv.select_track(kind, id)) else {
            return;
        };
        if result.is_ok() {
            self.remember_track(kind, id);
        }
        logged("select_track", result);
    }

    pub(super) fn select_secondary_subtitle(&mut self, id: Option<i64>) {
        let Some(item_id) = self.playback.item.as_ref().map(|item| item.id.clone()) else {
            return;
        };
        let key = id.and_then(|id| self.track_key(TrackKind::Subtitle, id));
        if id.is_some() && key.is_none() {
            return;
        }
        let Some(result) = self
            .mpv
            .as_ref()
            .map(|mpv| mpv.select_secondary_subtitle(id))
        else {
            return;
        };
        if result.is_ok() {
            self.track_prefs
                .memory
                .entry(item_id)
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
            item.stream.route.uses_source_indexes(),
        ))
    }

    fn remembered_id(&self, kind: TrackKind, key: &TrackKey) -> Option<i64> {
        let source_indexes = self
            .playback
            .item
            .as_ref()?
            .stream
            .route
            .uses_source_indexes();
        find_track(&self.playback.tracks, kind, key, source_indexes)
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
    fn apply_remembered_tracks(&mut self) {
        let Some(item) = self.playback.item.clone() else {
            return;
        };
        let remembered = self.track_prefs.memory.get(&item.id);
        let series_pref = item
            .series_id
            .as_ref()
            .and_then(|id| self.track_prefs.series.get(id))
            .cloned();
        let (preferred, global) = (&self.language, &self.track_prefs.global);
        let audio_lang = series_pref
            .as_ref()
            .and_then(|p| p.audio_lang.clone())
            .or_else(|| preferred.audio_lang.clone())
            .or_else(|| global.audio_lang.clone());
        let subtitles_enabled = series_pref
            .as_ref()
            .and_then(|p| p.subtitles_enabled)
            .or(preferred.subtitles_enabled)
            .or(global.subtitles_enabled)
            .unwrap_or(false);
        // language from the same scope that decided subtitles are on
        let subtitle_lang = series_pref
            .as_ref()
            .and_then(|p| p.subtitle_lang.clone())
            .or_else(|| {
                preferred
                    .subtitles_enabled
                    .and(preferred.subtitle_lang.clone())
            })
            .or_else(|| global.subtitle_lang.clone());

        let Some(mpv) = self.mpv.as_ref() else {
            return;
        };
        let audio = match remembered.and_then(|r| r.audio_key.as_ref()) {
            Some(key) => self.remembered_id(TrackKind::Audio, key),
            None => self.track_by_lang(TrackKind::Audio, audio_lang.as_deref()),
        };
        if let Some(id) = audio {
            logged("select_track", mpv.select_track(TrackKind::Audio, Some(id)));
        }

        let primary = match remembered {
            Some(r) if r.subtitle_off => Some(None),
            Some(r) if r.subtitle_key.is_some() => Some(
                r.subtitle_key
                    .as_ref()
                    .and_then(|key| self.remembered_id(TrackKind::Subtitle, key)),
            ),
            _ if subtitles_enabled => self
                .track_by_lang(TrackKind::Subtitle, subtitle_lang.as_deref())
                .map(Some),
            _ => None,
        };
        if let Some(id) = primary {
            logged("select_track", mpv.select_track(TrackKind::Subtitle, id));
        }
        if let Some(key) = remembered.and_then(|r| r.secondary_key.as_ref()) {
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
                mpv.select_secondary_subtitle(secondary),
            );
        }
    }

    fn track_by_lang(&self, kind: TrackKind, lang: Option<&str>) -> Option<i64> {
        let lang = lang?;
        self.playback
            .tracks
            .iter()
            .find(|t| {
                t.kind == kind
                    && t.lang
                        .as_deref()
                        .is_some_and(|l| crate::settings::same_language(l, lang))
            })
            .map(|t| t.id)
    }

    pub(super) fn toggle_subtitle(&mut self) {
        let tracks: Vec<&Track> = self
            .playback
            .tracks
            .iter()
            .filter(|t| t.kind == TrackKind::Subtitle)
            .collect();
        if let Some(selected) = tracks.iter().find(|t| t.selected) {
            let key = self.track_key(TrackKind::Subtitle, selected.id);
            self.select_track(TrackKind::Subtitle, None);
            if let Some(item) = &self.playback.item
                && let Some(choice) = self.track_prefs.memory.get_mut(&item.id)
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
                self.select_track(TrackKind::Subtitle, Some(id));
            }
        }
    }

    /// Selects the next track of `kind`, wrapping. Subtitle also cycles through "off".
    pub(super) fn cycle_track(&mut self, kind: TrackKind) {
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
        self.select_track(kind, id);
    }
}

fn track_key(track: &Track, tracks: &[Track], source_indexes: bool) -> TrackKey {
    let unique_title = track.title.as_ref().filter(|_| {
        !tracks.iter().any(|other| {
            other.id != track.id
                && other.kind == track.kind
                && other.external.is_some() == track.external.is_some()
                && other.title == track.title
                && other.lang == track.lang
        })
    });
    TrackKey {
        source_index: if source_indexes { track.ff_index } else { None },
        title: unique_title.cloned(),
        lang: track.lang.clone(),
        external: track.external.is_some(),
    }
}

fn find_track(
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
        key.title.is_some() && track.title == key.title && track.lang == key.lang
    });
    let id = matches.next()?.id;
    matches.next().is_none().then_some(id)
}

#[cfg(test)]
mod tests {
    use super::{SubtitleReadiness, find_track, track_key};
    use crate::mpv::{FileEvent, MpvEvent, Track, TrackKind};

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
            event: FileEvent::SubtitleAdded(Ok(())),
        };
        assert!(!late.is_current(Some(2)));
        let failed = MpvEvent::File {
            load: 1,
            event: FileEvent::SubtitleAdded(Err("404".into())),
        };
        assert!(!failed.is_current(Some(2)));
    }
}
