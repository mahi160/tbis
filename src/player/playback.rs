//! The current Episode/Movie's state and its server reports.

use std::sync::Arc;
use std::time::Instant;

use futures::channel::mpsc::UnboundedSender;
use gpui_kit::*;

use crate::config::{AutoSkip, Cap};
use crate::jellyfin::{Api, Item, Kind, PlaybackItem, Report, Segment, SegmentKind, step_below};
use crate::mpv::{BenchAction, EndReason, FileEvent, MpvEvent, PlayerEvent, Track};

use super::PlayerView;
use super::controls::StaticInfo;
use super::logged;
use super::reports::{Queued, Teardown};
use super::scrub::ScrubTiles;
use super::stalls::Stalls;
use super::sync::SubSync;
use super::tracks::SubtitleReadiness;

/// Seconds left in an Episode when the next one is offered.
const UP_NEXT_AT: f64 = 30.;
/// Seconds either side of the credits' offer that playback can be found in and still
/// be on it: past them it was sought away from.
const OFFER_LAPSE: f64 = 2.;
/// Seconds before a segment's end at which its skip button hides.
const SEGMENT_END_MARGIN: f64 = 0.5;
/// How far short of the duration an end of file may stop and still count as complete
/// when reading the stream had failed.
const END_TOLERANCE: f64 = 10.;
/// How long the reporter waits for mpv to stop reading a server stream.
const FILE_END_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
/// Shorter on quit, to leave time for HTTP inside GPUI's 200 ms quit budget.
const QUIT_END_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// Time-driven overlay state; a time update redraws a hidden-controls Player only when it changes.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct TimeOverlays {
    segment: Option<SegmentKind>,
    pub(super) up_next_left: Option<u64>,
}

#[derive(Clone)]
pub(super) struct PlayerError {
    pub(super) title: &'static str,
    pub(super) detail: SharedString,
}

pub(super) const START_FAILED: &str = "The player could not start";
pub(super) const LOAD_FAILED: &str = "This item could not be loaded";
pub(super) const STOPPED: &str = "Playback stopped";

/// The library item on screen and what has been learned or decided about it. A reload
/// of the same item (quality change, Retry) keeps it; the next item starts afresh.
#[derive(Clone)]
pub(super) struct About {
    /// The library item being played; reloaded from when the bitrate cap changes.
    pub(super) source: Item,
    /// Series title for an Episode, else the item's own name.
    pub(super) title: SharedString,
    /// `S01E01 · Name` under an Episode's series title.
    pub(super) subtitle: Option<SharedString>,
    /// Episode that Autoplay continues with.
    pub(super) next: Option<Item>,
    /// Episode before this one, for the previous button.
    pub(super) previous: Option<Item>,
    pub(super) next_cancelled: bool,
    /// Position at which Auto Skip reached the credits and put Up next on offer early,
    /// and at which it takes the offer.
    pub(super) credits_offer: Option<(f64, f64)>,
    /// Intro/credits ranges; empty until fetched or on servers without media segments.
    pub(super) segments: Vec<Segment>,
    /// `start` of the last segment skipped automatically, so seeking back into it plays it.
    pub(super) auto_skipped: Option<f64>,
    /// Now Playing artwork: Episode thumb or poster, fetched after load.
    pub(super) artwork_url: Option<String>,
    pub(super) artwork: Option<Vec<u8>>,
}

impl About {
    pub(super) fn new(item: &Item, api: &Api) -> Self {
        let (title, subtitle) = titles(item);
        Self {
            source: item.clone(),
            title,
            subtitle,
            next: None,
            previous: None,
            next_cancelled: false,
            credits_offer: None,
            segments: Vec::new(),
            auto_skipped: None,
            artwork_url: api.wide_image_url(item).or_else(|| api.poster_url(item)),
            artwork: None,
        }
    }
}

/// Everything tied to the current load of an item; replaced whole by `Playback::new`
/// so no field can be missed on reset (former bug: `play_next` cleared 14 fields by
/// hand and skipped `error`).
pub(super) struct Playback {
    pub(super) about: About,
    /// Position this load starts at (`None`: the server's resume point); a reload
    /// before the first time update keeps it rather than restarting at 0.
    pub(super) start_at: Option<f64>,
    pub(super) item: Option<Arc<PlaybackItem>>,
    pub(super) load: Option<i64>,
    pub(super) started: bool,
    retried_open: bool,
    /// Fails a retried open that never starts.
    retry_timeout: Task<()>,
    pub(super) subtitle_readiness: SubtitleReadiness,
    /// mpv's own track list, which `tracks` presents.
    pub(super) mpv_tracks: Vec<Track>,
    stalls: Stalls,
    /// The conversion's subtitle being fetched, by stream index; dropping it cancels.
    pub(super) fetching: Option<(i64, Task<()>)>,
    /// Numbers the fetches of this load; only the latest one's failure counts.
    pub(super) fetch_request: u32,
    /// Reading the stream warned or failed at some point during this load.
    read_failed: bool,
    pub(super) finished: bool,
    pub(super) time: f64,
    pub(super) duration: f64,
    /// Stream position mpv has buffered up to, in seconds; read on each time update.
    pub(super) buffered_until: f64,
    pub(super) scrubbing: Option<f64>,
    /// Time under the pointer while it hovers the timeline.
    pub(super) hover_time: Option<f64>,
    pub(super) scrub_tiles: Entity<ScrubTiles>,
    /// Time-driven overlays last drawn; see `PlayerView::time_overlays`.
    pub(super) overlays: TimeOverlays,
    /// Playback info's file/track values, read once; cleared when the tracks change.
    pub(super) info_static: Option<StaticInfo>,
    pub(super) tracks: Vec<Track>,
    /// Subtitle sync strip, while open.
    pub(super) sync: Option<SubSync>,
    pub(super) error: Option<PlayerError>,
    pub(super) reports: UnboundedSender<Queued>,
    pub(super) _load: Task<()>,
}

impl Playback {
    /// `reports` is the Player's one queue, so a replaced load's teardown reaches
    /// the server before the next load's Start.
    pub(super) fn new(
        about: About,
        reports: UnboundedSender<Queued>,
        cx: &mut Context<PlayerView>,
    ) -> Self {
        let scrub_tiles = cx.new(ScrubTiles::new);
        // redraws when a sheet arrives
        cx.observe(&scrub_tiles, |_, _, cx| cx.notify()).detach();
        Self {
            about,
            start_at: None,
            item: None,
            load: None,
            started: false,
            retried_open: false,
            retry_timeout: Task::ready(()),
            subtitle_readiness: SubtitleReadiness::default(),
            mpv_tracks: Vec::new(),
            stalls: Stalls::default(),
            fetching: None,
            fetch_request: 0,
            read_failed: false,
            finished: false,
            time: 0.,
            duration: 0.,
            buffered_until: 0.,
            scrubbing: None,
            hover_time: None,
            scrub_tiles,
            overlays: TimeOverlays::default(),
            info_static: None,
            tracks: Vec::new(),
            sync: None,
            error: None,
            reports,
            _load: Task::ready(()),
        }
    }
}

impl PlayerView {
    pub(super) fn report(&self, report: Report) {
        if matches!(report, Report::Progress)
            && (!self.playback.started || self.playback.load.is_none())
        {
            return;
        }
        if let Some(item) = &self.playback.item {
            let _ = self.playback.reports.unbounded_send(Queued::Report {
                report,
                item: item.clone(),
                seconds: self.playback.time,
                paused: self.paused,
            });
        }
    }

    /// Shows `message` under `title` and records it in the log.
    pub(super) fn fail(&mut self, title: &'static str, message: String) {
        crate::log::write(&format!("player error: {message}"));
        self.playback.error = Some(PlayerError {
            title,
            detail: message.into(),
        });
    }

    pub(super) fn on_mpv(&mut self, event: MpvEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !event.is_current(self.playback.load) {
            return;
        }
        let event = match event {
            MpvEvent::Player(event) => {
                self.on_player_event(event, window, cx);
                return;
            }
            MpvEvent::File { event, .. } => event,
        };
        match event {
            FileEvent::TimePos(time) => {
                self.playback.time = time;
                if cx.global::<AutoSkip>().0
                    && let Some(segment) = self.current_segment()
                    && self.playback.about.auto_skipped != Some(segment.start)
                {
                    self.playback.about.auto_skipped = Some(segment.start);
                    // credits with an Episode to follow offer it, to be cancelled in
                    // time, rather than jumping to it
                    if segment.kind == SegmentKind::Outro
                        && !self.playback.about.next_cancelled
                        && self.playback.about.next.is_some()
                    {
                        let mut until = time + UP_NEXT_AT;
                        if self.playback.duration > 0. {
                            until = until.min(self.playback.duration);
                        }
                        self.playback.about.credits_offer = Some((time, until));
                    } else {
                        self.skip(segment, window, cx);
                        return;
                    }
                }
                if let Some(next) = self.credits_run_out() {
                    self.playback.finished = true;
                    self.play_next(next, window, cx);
                    return;
                }
                let ahead = self
                    .mpv
                    .as_ref()
                    .and_then(|mpv| mpv.number("demuxer-cache-duration"))
                    .unwrap_or(0.);
                self.playback.buffered_until = time + ahead;
                self.sync_seek_bar(window, cx);
                self.sync_now_playing(window, cx);
                // with the controls hidden only the skip button, up-next card and sync
                // strip show time
                let overlays = self.time_overlays();
                if !self.controls_visible
                    && self.playback.sync.is_none()
                    && overlays == self.playback.overlays
                {
                    return;
                }
                self.playback.overlays = overlays;
            }
            // resume jump arrives before duration is known
            FileEvent::Duration(duration) => {
                self.playback.duration = duration;
                self.sync_seek_bar(window, cx);
            }
            FileEvent::Pause(paused) => {
                self.paused = paused;
                if self.playback.started {
                    self.report(Report::Progress);
                }
                self.show_controls(window, cx);
            }
            FileEvent::CoreIdle(idle) => self.core_idle = idle,
            FileEvent::Seek => self.playback.stalls.settle(Instant::now()),
            FileEvent::Stalled => self.stalled(cx),
            FileEvent::Tracks(tracks) => {
                self.tracks_changed(tracks, cx);
                self.sync_lines(cx);
            }
            FileEvent::FileLoaded => {
                self.playback.stalls.settle(Instant::now());
                if !self.playback.started {
                    if let Some(mpv) = &self.mpv {
                        let delay = self
                            .track_prefs
                            .playback
                            .get(&self.playback.about.source.id)
                            .and_then(|prefs| prefs.subtitle_delay)
                            .unwrap_or(0.);
                        for (name, value) in [
                            ("speed", self.speed),
                            ("sub-delay", delay),
                            ("audio-delay", self.audio_delay),
                        ] {
                            if let Err(err) = mpv.set_property(name, &value.to_string()) {
                                crate::log::write(&format!("failed to restore {name}: {err}"));
                            }
                        }
                    }
                    self.playback.started = true;
                    self.report(Report::Start);
                }
                self.add_external_subtitles(cx);
            }
            FileEvent::SubtitleAdded(purpose, result) => self.subtitle_added(purpose, result, cx),
            FileEvent::ReadFailed => {
                self.playback.read_failed = true;
                return;
            }
            FileEvent::EndFile(reason) => {
                let can_retry = !self.playback.retried_open && !self.playback.started;
                // mpv takes what arrived of a stream with no length of its own as the
                // duration, so after a failed read the server's runtime has a say
                let length = if self.playback.read_failed {
                    let runtime = self.playback.about.source.runtime_seconds();
                    self.playback.duration.max(runtime)
                } else {
                    self.playback.duration
                };
                match end_of_file(
                    reason,
                    length,
                    self.playback.time,
                    self.playback.read_failed,
                    can_retry,
                ) {
                    Ending::Retry => {
                        self.retry_open(cx);
                        return;
                    }
                    Ending::Failed(message) => self.end_and_fail(message),
                    Ending::Finished => {
                        self.playback.finished = true;
                        // unknown duration: keep the last position mpv reported
                        if self.playback.duration > 0. {
                            self.playback.time = self.playback.duration;
                        }
                        match self
                            .playback
                            .about
                            .next
                            .clone()
                            .filter(|_| !self.playback.about.next_cancelled)
                        {
                            Some(next) => self.play_next(next, window, cx),
                            None => self.close(window, cx),
                        }
                        return;
                    }
                    Ending::Stopped => {}
                }
            }
        }
        cx.notify();
    }

    /// Ends the load and shows why playback stopped.
    fn end_and_fail(&mut self, message: String) {
        self.end_current();
        self.fail(STOPPED, message);
    }

    /// Opens the same stream once more after the server closed it during open; only
    /// for a load that has neither retried nor played.
    fn retry_open(&mut self, cx: &mut Context<Self>) {
        self.playback.retried_open = true;
        crate::log::write(
            "player: retrying the same stream after the connection closed during open",
        );
        // The old file already ended: nothing of it to stop.
        self.playback.load = None;
        self.playback.read_failed = false;
        self.playback.tracks.clear();
        self.playback.mpv_tracks.clear();
        self.playback.fetching = None;
        self.playback.info_static = None;
        if let Some(load) = self.open(self.playback.time) {
            self.playback.retry_timeout = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(5))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.playback.load == Some(load) && !this.playback.started {
                        this.end_and_fail("Reconnecting timed out".into());
                        cx.notify();
                    }
                });
            });
        }
        cx.notify();
    }

    fn on_player_event(&mut self, event: PlayerEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event {
            PlayerEvent::Volume(volume) => {
                self.volume = volume;
                let shown = self.volume_slider.read(cx).value().end() as f64;
                if (shown - volume).abs() >= 0.5 {
                    self.volume_slider
                        .update(cx, |s, cx| s.set_value(volume as f32, window, cx));
                }
            }
            PlayerEvent::Mute(muted) => self.muted = muted,
            PlayerEvent::RenderFailed(err) => {
                self.fail(STOPPED, format!("Playback failed: {err}"));
                // video is gone for good; mpv would otherwise play on, unseen
                self.end_current();
                self.mpv = None;
                self.drop_pip(cx);
            }
        }
        cx.notify();
    }

    /// Segment the main window offers to skip: none while its video is in PiP.
    pub(super) fn active_segment(&self) -> Option<Segment> {
        self.current_segment().filter(|_| self.pip.is_none())
    }

    /// Segment the playhead is in, in either window, while playing without error.
    fn current_segment(&self) -> Option<Segment> {
        if self.playback.error.is_some() || self.playback.item.is_none() {
            return None;
        }
        let time = self.playback.time;
        // margin: a skip lands on `end`, so don't linger on the button there
        self.playback
            .about
            .segments
            .iter()
            .copied()
            .find(|s| s.start <= time && time < s.end - SEGMENT_END_MARGIN)
    }

    /// The main window's Skip button and key.
    pub(super) fn skip_segment(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(segment) = self.active_segment() {
            self.skip(segment, window, cx);
        }
    }

    /// The next Episode once the credits' offer has run its course. A seek past its end
    /// is not that, and one that lasts to the end of the file is left to the EOF.
    fn credits_run_out(&self) -> Option<Item> {
        let (_, until) = self.playback.about.credits_offer?;
        let time = self.playback.time;
        let ran_out = (until..until + OFFER_LAPSE).contains(&time)
            && (self.playback.duration <= 0. || until < self.playback.duration - OFFER_LAPSE);
        self.up_next().filter(|_| ran_out).cloned()
    }

    /// When the credits' offer is taken, while the position is within it.
    fn offered_until(&self) -> Option<f64> {
        let (from, until) = self.playback.about.credits_offer?;
        let time = self.playback.time;
        (from - OFFER_LAPSE..until + OFFER_LAPSE)
            .contains(&time)
            .then_some(until)
    }

    /// Seeks past `segment`. Skipping credits with Autoplay pending plays the next
    /// Episode instead, counting this one watched like Play now.
    fn skip(&mut self, segment: Segment, window: &mut Window, cx: &mut Context<Self>) {
        if segment.kind == SegmentKind::Outro
            && !self.playback.about.next_cancelled
            && let Some(next) = self.playback.about.next.clone()
        {
            self.playback.finished = true;
            self.play_next(next, window, cx);
            return;
        }
        self.with_mpv("seek", |mpv| mpv.seek(segment.end));
        // in PiP this would only raise the main window's controls over its notice
        if self.pip.is_none() {
            self.refocus(window, cx);
        }
    }

    /// What the time-driven overlays show: the skip button's segment and the up-next
    /// card's whole-second countdown.
    pub(super) fn time_overlays(&self) -> TimeOverlays {
        TimeOverlays {
            segment: self.active_segment().map(|s| s.kind),
            up_next_left: self.up_next().map(|_| {
                let ends = self.offered_until().unwrap_or(self.playback.duration);
                (ends - self.playback.time).max(0.).ceil() as u64
            }),
        }
    }

    /// Next Episode while it is on offer and not cancelled: the last 30s, or the 30s
    /// from where Auto Skip reached the credits. Whichever window has the video shows
    /// the card.
    pub(super) fn up_next(&self) -> Option<&Item> {
        let near_end = self.playback.duration > 0.
            && self.playback.duration - self.playback.time <= UP_NEXT_AT;
        if (near_end || self.offered_until().is_some())
            && !self.playback.about.next_cancelled
            && self.playback.error.is_none()
        {
            self.playback.about.next.as_ref()
        } else {
            None
        }
    }

    /// Loads the next Episode. Caller sets `finished` beforehand: the EOF path, Play
    /// now/Enter and skipped credits count the current Episode watched, the Next and
    /// Previous buttons and keys do not.
    pub(super) fn play_next(&mut self, next: Item, window: &mut Window, cx: &mut Context<Self>) {
        // no mpv: keep its error rather than a blank Player that never loads
        if self.mpv.is_none() {
            return;
        }
        if let Some(mpv) = &self.mpv {
            mpv.bench_action(BenchAction::Episode, std::time::Instant::now());
        }
        self.end_current();
        self.with_mpv("set_pause", |mpv| mpv.set_pause(false));
        self.paused = false;
        let about = About::new(&next, &self.api);
        self.playback = Playback::new(about, self.playback.reports.clone(), cx);
        self.restore_item_preferences();
        self.seek.update(cx, |s, cx| s.set_value(0., window, cx));
        self.load(next.id, None, cx);
        self.refocus(window, cx);
    }

    /// Caps the stream at `cap` for the rest of this Player, reloading the current item
    /// from where it is. Pause carries over.
    pub(super) fn set_max_bitrate(&mut self, cap: Cap, cx: &mut Context<Self>) {
        // no mpv: keep its "Cannot start player" error rather than a blank reload
        if cap == self.max_bitrate_mbps || self.mpv.is_none() {
            return;
        }
        self.max_bitrate_mbps = cap;
        let prefs = self
            .track_prefs
            .playback
            .entry(self.playback.about.source.id.clone())
            .or_default();
        prefs.bitrate_set = true;
        prefs.max_bitrate_mbps = cap;
        self.reload_current(cx);
    }

    /// On Auto, a connection that keeps running dry gets the next limit down. It never
    /// goes back up during a play: that would restart the stream to find out.
    fn stalled(&mut self, cx: &mut Context<Self>) {
        if self.max_bitrate_mbps != Cap::Auto || !self.playback.stalls.one_too_many(Instant::now())
        {
            return;
        }
        let Some(item) = &self.playback.item else {
            return;
        };
        let playing = (item.stream.cap)
            .map(|mbps| u64::from(mbps) * 1_000_000)
            .or(item.bitrate());
        let Some(mbps) = playing.and_then(step_below) else {
            return;
        };
        self.api.assume_link(mbps);
        self.reload_current(cx);
        self.flash(
            format!("Slow connection: quality lowered to {mbps} Mbps"),
            cx,
        );
    }

    /// Restarts the current item in a fresh session from where it is (else its start
    /// point); also the error panel's Retry.
    pub(super) fn reload_current(&mut self, cx: &mut Context<Self>) {
        let about = self.playback.about.clone();
        let id = about.source.id.clone();
        let at = if self.playback.item.is_some() {
            Some(self.playback.time)
        } else {
            self.playback.start_at
        };
        if let Some(mpv) = &self.mpv {
            mpv.bench_action(BenchAction::Reload, std::time::Instant::now());
        }
        self.end_current();
        self.playback = Playback::new(about, self.playback.reports.clone(), cx);
        self.load(id, at, cx);
        cx.notify();
    }

    /// Stops the current stream and queues its server teardown.
    pub(super) fn end_current(&mut self) {
        if let Some(teardown) = self.release_stream() {
            self.queue_teardown(teardown);
        }
    }

    pub(super) fn queue_teardown(&self, teardown: Teardown) {
        let _ = self
            .playback
            .reports
            .unbounded_send(Queued::Teardown(teardown, FILE_END_WAIT));
    }

    pub(super) fn queue_teardown_for_quit(&self, teardown: Teardown) {
        let _ = self
            .playback
            .reports
            .unbounded_send(Queued::Teardown(teardown, QUIT_END_WAIT));
    }

    /// Stops mpv reading the current stream; the one place a load ends. Returns what
    /// the server still needs to hear, `None` when nothing was loaded.
    pub(super) fn release_stream(&mut self) -> Option<Teardown> {
        let load = self.playback.load.take()?;
        let item = self.playback.item.clone()?;
        let ended = self.mpv.as_ref().and_then(|mpv| {
            // subscribe before stop, so this file's end cannot be missed
            let ended = (item.stream.route.has_encoder()).then(|| mpv.file_ended(load));
            logged("stop", mpv.stop());
            ended
        });
        let started = std::mem::take(&mut self.playback.started);
        Some(Teardown {
            item,
            ended,
            stopped: started.then_some((self.playback.time, self.paused)),
            played: self.playback.finished,
        })
    }

    pub(super) fn restore_item_preferences(&mut self) {
        let prefs = self
            .track_prefs
            .playback
            .get(&self.playback.about.source.id)
            .copied()
            .unwrap_or_default();
        self.speed = prefs.speed.unwrap_or(1.);
        self.audio_delay = 0.;
        self.hud = None;
        self.max_bitrate_mbps = if prefs.bitrate_set {
            prefs.max_bitrate_mbps
        } else {
            self.default_bitrate_mbps
        };
    }

    pub(super) fn set_speed(&mut self, speed: f64) {
        if let Some(mpv) = self.mpv.as_ref()
            && mpv.set_speed(speed).is_ok()
        {
            self.speed = speed;
            self.track_prefs
                .playback
                .entry(self.playback.about.source.id.clone())
                .or_default()
                .speed = Some(speed);
        }
    }

    /// Jellyfin's own chapter list (not mpv's embedded one -- present on more files,
    /// carries a name); the one whose start is at or before `self.playback.time`.
    pub(super) fn chapter_index(&self) -> Option<usize> {
        let chapters = &self.playback.item.as_ref()?.chapters;
        if chapters.is_empty() {
            return None;
        }
        Some(
            chapters
                .iter()
                .rposition(|c| c.start_seconds() <= self.playback.time)
                .unwrap_or(0),
        )
    }

    /// `direction`: -1 previous, 1 next. More than 3s into the current chapter,
    /// "previous" restarts it instead of skipping to the one before (DVD-player convention).
    pub(super) fn seek_chapter(&mut self, direction: i32) {
        let Some(item) = self.playback.item.clone() else {
            return;
        };
        if item.chapters.is_empty() {
            return;
        }
        let current = self.chapter_index().unwrap_or(0);
        let restart =
            direction < 0 && self.playback.time - item.chapters[current].start_seconds() > 3.;
        let target = if restart {
            current
        } else {
            (current as i32 + direction).clamp(0, item.chapters.len() as i32 - 1) as usize
        };
        self.with_mpv("seek", |mpv| {
            mpv.seek(item.chapters[target].start_seconds())
        });
    }
}

/// What an end of file means for the current load.
#[derive(Debug, PartialEq)]
enum Ending {
    /// Open the same stream once more.
    Retry,
    /// Playback stopped short, for this reason.
    Failed(String),
    /// The item was played to its end.
    Finished,
    /// Stopped or replaced: nothing to do.
    Stopped,
}

/// Reads `reason` against how far playback got; `can_retry`: this load has neither
/// retried nor played.
fn end_of_file(
    reason: EndReason,
    duration: f64,
    time: f64,
    read_failed: bool,
    can_retry: bool,
) -> Ending {
    match reason {
        EndReason::TransportLost if can_retry => Ending::Retry,
        EndReason::TransportLost => {
            Ending::Failed("The connection closed before playback started".into())
        }
        EndReason::Incomplete if duration <= 0. || duration - time > 1. => {
            Ending::Failed("The stream ended before the video was complete".into())
        }
        // A lost stream mpv reports as a normal end: not completion, so keep the
        // position and offer Retry. Both signs are needed: recovered hiccups fail
        // reads too, and a file's declared duration can overshoot.
        EndReason::Eof if read_failed && duration - time > END_TOLERANCE => {
            Ending::Failed("The stream ended early. Retry to resume where it stopped.".into())
        }
        EndReason::Eof | EndReason::Incomplete => Ending::Finished,
        EndReason::Stopped => Ending::Stopped,
        EndReason::Failed(err) => Ending::Failed(format!("Playback failed: {err}")),
    }
}

/// Series name over `S01E01 · Name` for Episodes; else just the name.
fn titles(item: &Item) -> (SharedString, Option<SharedString>) {
    let name = item.display_name().to_string();
    match (
        item.kind == Kind::Episode,
        &item.series_name,
        item.parent_index_number,
        item.index_number,
    ) {
        (true, Some(series), Some(season), Some(episode)) => (
            series.clone().into(),
            Some(
                format!(
                    "{} \u{b7} {name}",
                    crate::jellyfin::episode_code(season, episode)
                )
                .into(),
            ),
        ),
        _ => (name.into(), None),
    }
}

#[cfg(test)]
mod tests {
    use super::{END_TOLERANCE, Ending, end_of_file};
    use crate::mpv::EndReason;

    fn failed(ending: Ending) -> bool {
        matches!(ending, Ending::Failed(_))
    }

    #[test]
    fn a_cut_short_file_fails_unless_it_reached_the_last_second() {
        let ends =
            |duration, time| end_of_file(EndReason::Incomplete, duration, time, false, false);
        assert_eq!(ends(100., 99.), Ending::Finished);
        assert!(failed(ends(100., 98.9)));
        // unknown duration: nothing says it completed
        assert!(failed(ends(0., 0.)));
    }

    #[test]
    fn an_early_eof_fails_only_beyond_the_tolerance_after_a_read_failure() {
        let ends = |time, read_failed| end_of_file(EndReason::Eof, 100., time, read_failed, false);
        assert_eq!(ends(100. - END_TOLERANCE, true), Ending::Finished);
        assert!(failed(ends(99. - END_TOLERANCE, true)));
        assert_eq!(ends(0., false), Ending::Finished);
    }

    #[test]
    fn a_lost_connection_is_retried_only_when_the_load_still_may() {
        let ends = |can_retry| end_of_file(EndReason::TransportLost, 0., 0., false, can_retry);
        assert_eq!(ends(true), Ending::Retry);
        assert!(failed(ends(false)));
    }
}
