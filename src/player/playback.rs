//! The current Episode/Movie's state and its server reports.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use futures::channel::{
    mpsc::{self, UnboundedSender},
    oneshot,
};
use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::*;

use crate::config::{AUTO_MBPS, AutoSkip};
use crate::jellyfin::{Api, Item, Kind, PlaybackItem, Report, Segment, SegmentKind, step_below};
use crate::mpv::{BenchAction, EndReason, FileEvent, MpvEvent, PlayerEvent, Track};

use super::PlayerView;
use super::controls::StaticInfo;
use super::logged;
use super::scrub::ScrubTiles;
use super::sync::SubSync;
use super::tracks::SubtitleReadiness;

/// Seconds left in an Episode when the next one is offered.
const UP_NEXT_AT: f64 = 30.;
/// Seconds before a segment's end at which its skip button hides.
const SEGMENT_END_MARGIN: f64 = 0.5;
/// How far short of the duration an end of file may stop and still count as complete
/// when reading the stream had failed.
const END_TOLERANCE: f64 = 10.;
/// How long after teardown a never-started encoder is deleted again.
const LATE_ENCODER: std::time::Duration = std::time::Duration::from_millis(500);
/// How long the reporter waits for mpv to stop reading a server stream.
const FILE_END_WAIT: std::time::Duration = std::time::Duration::from_secs(1);
/// Shorter on quit, to leave time for HTTP inside GPUI's 200 ms quit budget.
const QUIT_END_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// Time-driven overlay state; a time update redraws a hidden-controls Player only when it changes.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) struct TimeOverlays {
    segment: Option<SegmentKind>,
    up_next_left: Option<u64>,
}

/// Server update queued by the Player; sent in order, even after it closes.
pub(super) enum Queued {
    Report {
        report: Report,
        item: Arc<PlaybackItem>,
        seconds: f64,
        paused: bool,
    },
    /// `wait` bounds how long mpv may take to stop reading.
    Teardown(Teardown, std::time::Duration),
    /// Answered once everything queued before it has been sent.
    Flushed(oneshot::Sender<()>),
}

/// What the server still needs once mpv lets go of a stream: Stopped (or, never
/// started, just the encoder deleted), and Played when it finished.
pub(super) struct Teardown {
    item: Arc<PlaybackItem>,
    /// A server route's file end: the encoder is deleted only once mpv stops reading,
    /// else its next request restarts it.
    ended: Option<oneshot::Receiver<()>>,
    /// Position and pause state for Stopped; `None`: playback never started.
    stopped: Option<(f64, bool)>,
    played: bool,
}

impl Teardown {
    /// For a stream mpv never opened.
    pub(super) fn unopened(item: Arc<PlaybackItem>) -> Self {
        Self {
            item,
            ended: None,
            stopped: None,
            played: false,
        }
    }

    /// `wait` bounds how long mpv may take to stop reading; `sleep` is the timer.
    async fn run<F: Future<Output = ()>>(
        self,
        api: &Api,
        sleep: &impl Fn(std::time::Duration) -> F,
        wait: std::time::Duration,
    ) -> anyhow::Result<()> {
        if let Some(ended) = self.ended {
            let _ = futures::future::select(ended, Box::pin(sleep(wait))).await;
        }
        let result = match self.stopped {
            Some((seconds, paused)) => {
                api.report(Report::Stopped, &self.item, seconds, paused)
                    .await
            }
            None if self.item.stream.route.has_encoder() => {
                let _ = api.stop_encoder(&self.item).await;
                // Jellyfin may register a job for a request it accepted before teardown.
                sleep(LATE_ENCODER).await;
                api.stop_encoder(&self.item).await
            }
            None => Ok(()),
        };
        // explicit: Stopped near end alone depends on server's resume thresholds
        if self.played {
            return result.and(api.set_played(&self.item.id, true).await);
        }
        result
    }
}

#[derive(Clone)]
pub(super) struct PlayerError {
    pub(super) title: &'static str,
    pub(super) detail: SharedString,
}

pub(super) const START_FAILED: &str = "The player could not start";
pub(super) const LOAD_FAILED: &str = "This item could not be loaded";
pub(super) const STOPPED: &str = "Playback stopped";

/// Everything tied to the Episode/Movie currently loaded; replaced whole by
/// Auto lowers the quality at this many stalls within `STALL_WINDOW`.
const STALLS: usize = 3;
const STALL_WINDOW: Duration = Duration::from_secs(120);
/// Waiting for data this soon after a start or a seek is to be expected.
const SETTLING: Duration = Duration::from_secs(10);

/// When playback ran out of data, leaving out the waits a start or a seek causes.
#[derive(Default)]
pub(super) struct Stalls {
    /// `None` until the file has started.
    quiet_until: Option<Instant>,
    at: VecDeque<Instant>,
}

impl Stalls {
    fn settle(&mut self, now: Instant) {
        self.quiet_until = Some(now + SETTLING);
    }

    /// Counts a stall at `now`; whether that makes too many.
    fn one_too_many(&mut self, now: Instant) -> bool {
        if self.quiet_until.is_none_or(|until| now < until) {
            return false;
        }
        self.at.push_back(now);
        self.at.retain(|at| now.duration_since(*at) <= STALL_WINDOW);
        self.at.len() >= STALLS
    }
}

/// `Playback::new` on Autoplay so no field can be missed on reset (former bug:
/// `play_next` cleared 14 fields by hand and skipped `error`).
pub(super) struct Playback {
    /// The library item being played; reloaded from when the bitrate cap changes.
    pub(super) source: Item,
    /// Position this load starts at (`None`: the server's resume point); a reload
    /// before the first time update keeps it rather than restarting at 0.
    pub(super) start_at: Option<f64>,
    /// Series title for an Episode, else the item's own name.
    pub(super) title: SharedString,
    /// `S01E01 · Name` under an Episode's series title.
    pub(super) subtitle: Option<SharedString>,
    pub(super) item: Option<Arc<PlaybackItem>>,
    pub(super) load: Option<i64>,
    /// Episode that Autoplay continues with.
    pub(super) next: Option<Item>,
    /// Episode before this one, for the previous button.
    pub(super) previous: Option<Item>,
    pub(super) next_cancelled: bool,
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
    /// `start` of the last segment skipped automatically, so seeking back into it plays it.
    pub(super) auto_skipped: Option<f64>,
    /// Time-driven overlays last drawn; see `PlayerView::time_overlays`.
    pub(super) overlays: TimeOverlays,
    /// Playback info's file/track values, read once; cleared when the tracks change.
    pub(super) info_static: Option<StaticInfo>,
    pub(super) tracks: Vec<Track>,
    /// Subtitle sync strip, while open.
    pub(super) sync: Option<SubSync>,
    pub(super) error: Option<PlayerError>,
    /// Intro/credits ranges; empty until fetched or on servers without media segments.
    pub(super) segments: Vec<Segment>,
    /// Now Playing artwork: Episode thumb or poster, fetched after load.
    pub(super) artwork_url: Option<String>,
    pub(super) artwork: Option<Vec<u8>>,
    pub(super) reports: UnboundedSender<Queued>,
    pub(super) _load: Task<()>,
}

impl Playback {
    /// `reports` is the Player's one queue, so a replaced load's teardown reaches
    /// the server before the next load's Start.
    pub(super) fn new(
        item: &Item,
        api: &Api,
        reports: UnboundedSender<Queued>,
        cx: &mut Context<PlayerView>,
    ) -> Self {
        let (title, subtitle) = titles(item);
        let scrub_tiles = cx.new(ScrubTiles::new);
        // redraws when a sheet arrives
        cx.observe(&scrub_tiles, |_, _, cx| cx.notify()).detach();
        Self {
            source: item.clone(),
            start_at: None,
            title,
            subtitle,
            item: None,
            load: None,
            next: None,
            previous: None,
            next_cancelled: false,
            started: false,
            retried_open: false,
            retry_timeout: Task::ready(()),
            subtitle_readiness: SubtitleReadiness::default(),
            mpv_tracks: Vec::new(),
            stalls: Stalls::default(),
            fetching: None,
            read_failed: false,
            finished: false,
            time: 0.,
            duration: 0.,
            buffered_until: 0.,
            scrubbing: None,
            hover_time: None,
            scrub_tiles,
            auto_skipped: None,
            overlays: TimeOverlays::default(),
            info_static: None,
            tracks: Vec::new(),
            sync: None,
            error: None,
            segments: Vec::new(),
            artwork_url: api.wide_image_url(item).or_else(|| api.poster_url(item)),
            artwork: None,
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
                    && self.playback.auto_skipped != Some(segment.start)
                {
                    self.playback.auto_skipped = Some(segment.start);
                    self.skip(segment, window, cx);
                    return;
                }
                let ahead = self
                    .mpv
                    .as_ref()
                    .and_then(|mpv| mpv.property("demuxer-cache-duration"))
                    .and_then(|v| v.parse::<f64>().ok())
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
                            .get(&self.playback.source.id)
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
            FileEvent::SubtitleAdded(result) => self.subtitle_added(result, cx),
            FileEvent::ReadFailed => {
                self.playback.read_failed = true;
                return;
            }
            FileEvent::EndFile(EndReason::TransportLost) => {
                if self.retry_open(cx) {
                    return;
                }
                self.end_current();
                self.fail(
                    STOPPED,
                    "The connection closed before playback started".into(),
                );
            }
            FileEvent::EndFile(EndReason::Incomplete)
                if self.playback.duration <= 0.
                    || self.playback.duration - self.playback.time > 1. =>
            {
                self.end_current();
                self.fail(
                    STOPPED,
                    "The stream ended before the video was complete".into(),
                );
            }
            // A lost stream mpv reports as a normal end: not completion, so keep the
            // position and offer Retry. Both signs are needed: recovered hiccups fail
            // reads too, and a file's declared duration can overshoot.
            FileEvent::EndFile(EndReason::Eof)
                if self.playback.read_failed
                    && self.playback.duration - self.playback.time > END_TOLERANCE =>
            {
                self.end_current();
                self.fail(
                    STOPPED,
                    "The stream ended early. Retry to resume where it stopped.".into(),
                );
            }
            FileEvent::EndFile(EndReason::Eof | EndReason::Incomplete) => {
                self.playback.finished = true;
                // unknown duration: keep the last position mpv reported
                if self.playback.duration > 0. {
                    self.playback.time = self.playback.duration;
                }
                match self
                    .playback
                    .next
                    .clone()
                    .filter(|_| !self.playback.next_cancelled)
                {
                    Some(next) => self.play_next(next, window, cx),
                    None => self.close(window, cx),
                }
                return;
            }
            FileEvent::EndFile(EndReason::Stopped) => {}
            FileEvent::EndFile(EndReason::Failed(err)) => {
                self.end_current();
                self.fail(STOPPED, format!("Playback failed: {err}"));
            }
        }
        cx.notify();
    }

    /// Opens the same stream once more after the server closed it during open; `false`
    /// when this load already retried or played.
    fn retry_open(&mut self, cx: &mut Context<Self>) -> bool {
        if self.playback.retried_open || self.playback.started {
            return false;
        }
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
                        this.end_current();
                        this.fail(STOPPED, "Reconnecting timed out".into());
                        cx.notify();
                    }
                });
            });
        }
        cx.notify();
        true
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
        if self.playback.error.is_some() {
            return None;
        }
        let time = self.playback.time;
        // margin: a skip lands on `end`, so don't linger on the button there
        self.playback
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

    /// Seeks past `segment`. Skipping credits with Autoplay pending plays the next
    /// Episode instead, counting this one watched like Play now.
    fn skip(&mut self, segment: Segment, window: &mut Window, cx: &mut Context<Self>) {
        if segment.kind == SegmentKind::Outro
            && !self.playback.next_cancelled
            && let Some(next) = self.playback.next.clone()
        {
            self.playback.finished = true;
            self.play_next(next, window, cx);
            return;
        }
        if let Some(mpv) = self.mpv.as_ref() {
            logged("seek", mpv.seek(segment.end));
        }
        // in PiP this would only raise the main window's controls over its notice
        if self.pip.is_none() {
            self.refocus(window, cx);
        }
    }

    /// What the time-driven overlays show: the skip button's segment and the up-next
    /// card's whole-second countdown.
    fn time_overlays(&self) -> TimeOverlays {
        TimeOverlays {
            segment: self.active_segment().map(|s| s.kind),
            up_next_left: self
                .up_next()
                .map(|_| (self.playback.duration - self.playback.time).max(0.).ceil() as u64),
        }
    }

    /// Next Episode while its card should show: last 30s, not cancelled, not in PiP.
    pub(super) fn up_next(&self) -> Option<&Item> {
        let near_end = self.playback.duration > 0.
            && self.playback.duration - self.playback.time <= UP_NEXT_AT;
        if near_end
            && !self.playback.next_cancelled
            && self.playback.error.is_none()
            && self.pip.is_none()
        {
            self.playback.next.as_ref()
        } else {
            None
        }
    }

    /// Loads the next Episode. Caller sets `finished` beforehand: the EOF path and
    /// Play now/Enter count the current Episode watched, the skip button does not.
    pub(super) fn play_next(&mut self, next: Item, window: &mut Window, cx: &mut Context<Self>) {
        // no mpv: keep its error rather than a blank Player that never loads
        if self.mpv.is_none() {
            return;
        }
        if let Some(mpv) = &self.mpv {
            mpv.bench_action(BenchAction::Episode, std::time::Instant::now());
        }
        self.end_current();
        if let Some(mpv) = &self.mpv {
            logged("set_pause", mpv.set_pause(false));
        }
        self.paused = false;
        self.playback = Playback::new(&next, &self.api, self.playback.reports.clone(), cx);
        self.restore_item_preferences();
        self.seek.update(cx, |s, cx| s.set_value(0., window, cx));
        self.load(next.id, None, cx);
        self.refocus(window, cx);
    }

    /// Caps the stream at `mbps` (`None`: the original file) for the rest of this
    /// Player, reloading the current item from where it is. Pause carries over.
    pub(super) fn set_max_bitrate(&mut self, mbps: Option<u32>, cx: &mut Context<Self>) {
        // no mpv: keep its "Cannot start player" error rather than a blank reload
        if mbps == self.max_bitrate_mbps || self.mpv.is_none() {
            return;
        }
        self.max_bitrate_mbps = mbps;
        let prefs = self
            .track_prefs
            .playback
            .entry(self.playback.source.id.clone())
            .or_default();
        prefs.bitrate_set = true;
        prefs.max_bitrate_mbps = mbps;
        self.reload_current(cx);
    }

    /// On Auto, a connection that keeps running dry gets the next limit down. It never
    /// goes back up during a play: that would restart the stream to find out.
    fn stalled(&mut self, cx: &mut Context<Self>) {
        if self.max_bitrate_mbps != Some(AUTO_MBPS)
            || !self.playback.stalls.one_too_many(Instant::now())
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
        let item = self.playback.source.clone();
        let at = if self.playback.item.is_some() {
            Some(self.playback.time)
        } else {
            self.playback.start_at
        };
        if let Some(mpv) = &self.mpv {
            mpv.bench_action(BenchAction::Reload, std::time::Instant::now());
        }
        self.end_current();
        self.playback = Playback::new(&item, &self.api, self.playback.reports.clone(), cx);
        self.load(item.id, at, cx);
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
            .get(&self.playback.source.id)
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
                .entry(self.playback.source.id.clone())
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
        if let Some(mpv) = self.mpv.as_ref() {
            logged("seek", mpv.seek(item.chapters[target].start_seconds()));
        }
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

impl Queued {
    async fn send<F: Future<Output = ()>>(
        self,
        api: &Api,
        sleep: &impl Fn(std::time::Duration) -> F,
    ) -> anyhow::Result<()> {
        match self {
            Self::Report {
                report,
                item,
                seconds,
                paused,
            } => api.report(report, &item, seconds, paused).await,
            Self::Teardown(teardown, wait) => teardown.run(api, sleep, wait).await,
            Self::Flushed(done) => {
                let _ = done.send(());
                Ok(())
            }
        }
    }

    /// The pause state, if this is a Progress report for `session`.
    fn progress_of(&self, session: &str) -> Option<bool> {
        match self {
            Self::Report {
                report: Report::Progress,
                item,
                paused,
                ..
            } if item.stream.session_id == session => Some(*paused),
            _ => None,
        }
    }
}

/// Adds `next` to the waiting messages, first dropping the Progress it makes obsolete:
/// only its own stream's, and only back to the last message of any other sort, so
/// nothing else is dropped or reordered. A Stopped or a teardown obsoletes all of it. A
/// Progress obsoletes the one with the same pause state, so at most two wait: the
/// newest, and the other side of the last pause or resume.
fn enqueue(pending: &mut VecDeque<Queued>, next: Queued) {
    let (item, keeps) = match &next {
        Queued::Report {
            report,
            item,
            paused,
            ..
        } => (item, matches!(report, Report::Progress).then_some(!*paused)),
        Queued::Teardown(teardown, _) => (&teardown.item, None),
        Queued::Flushed(_) => {
            pending.push_back(next);
            return;
        }
    };
    let session = item.stream.session_id.as_str();
    let run = pending
        .iter()
        .rev()
        .take_while(|queued| queued.progress_of(session).is_some())
        .count();
    let earlier = pending.split_off(pending.len() - run);
    pending.extend(
        earlier
            .into_iter()
            .filter(|queued| keeps.is_some() && queued.progress_of(session) == keeps),
    );
    pending.push_back(next);
}

/// Sends queued messages one at a time until every sender is gone and nothing waits.
async fn drain<F: Future<Output = ()>>(
    api: Api,
    sleep: impl Fn(std::time::Duration) -> F,
    mut rx: mpsc::UnboundedReceiver<Queued>,
) {
    let mut pending = VecDeque::new();
    loop {
        let queued = match pending.pop_front() {
            Some(queued) => queued,
            None => match rx.next().await {
                Some(queued) => queued,
                None => break,
            },
        };
        let mut sending = pin!(queued.send(&api, &sleep).fuse());
        // keep taking messages while the request is in flight, so a slow server
        // leaves no backlog of obsolete positions
        let sent = loop {
            futures::select_biased! {
                arrived = rx.next() => if let Some(arrived) = arrived {
                    enqueue(&mut pending, arrived);
                },
                sent = sending => break sent,
            }
        };
        if let Err(err) = sent {
            crate::log::write(&format!("playback report failed: {err}"));
        }
    }
}

/// The one report queue, so the server sees every Player's reports in order, and quit
/// can wait for the ones an earlier close left behind.
#[derive(Clone)]
pub struct Reporter(UnboundedSender<Queued>);

impl Reporter {
    pub fn new(api: Api, cx: &App) -> Self {
        let (tx, rx) = mpsc::unbounded::<Queued>();
        let executor = cx.background_executor().clone();
        let sleep = move |wait| executor.timer(wait);
        cx.background_executor()
            .spawn(drain(api, sleep, rx))
            .detach();
        Self(tx)
    }

    pub(super) fn sender(&self) -> UnboundedSender<Queued> {
        self.0.clone()
    }

    /// Resolves once everything queued so far has been sent.
    pub fn flush(&self) -> impl Future<Output = ()> + use<> {
        let (done, flushed) = oneshot::channel();
        let _ = self.0.unbounded_send(Queued::Flushed(done));
        async move {
            let _ = flushed.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use futures::channel::{mpsc, oneshot};

    use super::{Queued, Teardown, drain, enqueue};
    use crate::jellyfin::tests::{Request, api_for, scripted_server};
    use crate::jellyfin::{Conversion, PlaybackItem, Report, Route};

    fn item(session: &str) -> Arc<PlaybackItem> {
        let mut item: PlaybackItem =
            serde_json::from_value(serde_json::json!({ "Id": session })).unwrap();
        item.stream.session_id = session.into();
        Arc::new(item)
    }

    fn report(report: Report, session: &str, seconds: f64, paused: bool) -> Queued {
        Queued::Report {
            report,
            item: item(session),
            seconds,
            paused,
        }
    }

    /// Compact form of what waits, for comparing whole queues.
    fn shape(pending: &VecDeque<Queued>) -> Vec<String> {
        pending
            .iter()
            .map(|queued| match queued {
                Queued::Report {
                    report,
                    item,
                    seconds,
                    paused,
                } => {
                    let kind = match report {
                        Report::Start => "start",
                        Report::Progress => "progress",
                        Report::Stopped => "stopped",
                    };
                    let paused = if *paused { " paused" } else { "" };
                    format!("{} {kind} {seconds}{paused}", item.id)
                }
                Queued::Teardown(teardown, _) => format!("{} teardown", teardown.item.id),
                Queued::Flushed(_) => "flush".into(),
            })
            .collect()
    }

    #[test]
    fn auto_counts_only_stalls_a_start_or_seek_does_not_explain() {
        let start = std::time::Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut stalls = super::Stalls::default();
        // still opening
        assert!(!stalls.one_too_many(at(1)));
        stalls.settle(at(2));
        for second in [5, 8, 11] {
            assert!(!stalls.one_too_many(at(second)), "{second}");
        }
        stalls.settle(at(20));
        for (second, too_many) in [(25, false), (40, false), (50, false), (60, true)] {
            assert_eq!(stalls.one_too_many(at(second)), too_many, "{second}");
        }
        // far apart, they are hiccups
        let mut stalls = super::Stalls::default();
        stalls.settle(at(0));
        for second in [100, 300, 500, 700] {
            assert!(!stalls.one_too_many(at(second)));
        }
    }

    #[test]
    fn only_superseded_progress_of_the_same_stream_is_dropped() {
        use Report::{Progress, Start};
        let mut pending = VecDeque::new();
        for queued in [
            report(Start, "a", 0., false),
            report(Progress, "a", 10., false),
            report(Progress, "a", 11., true),
            report(Progress, "a", 12., false),
            report(Progress, "a", 13., true),
        ] {
            enqueue(&mut pending, queued);
        }
        // one per pause state, newest last
        assert_eq!(
            shape(&pending),
            ["a start 0", "a progress 12", "a progress 13 paused"]
        );

        // a teardown supersedes what still waits for its stream, and nothing across streams
        for queued in [
            Queued::Teardown(Teardown::unopened(item("a")), Duration::ZERO),
            report(Start, "b", 0., false),
            report(Progress, "b", 1., false),
            report(Progress, "a", 15., false),
            report(Progress, "b", 2., false),
        ] {
            enqueue(&mut pending, queued);
        }
        assert_eq!(
            shape(&pending),
            [
                "a start 0",
                "a teardown",
                "b start 0",
                "b progress 1",
                "a progress 15",
                "b progress 2",
            ]
        );
    }

    #[test]
    fn a_load_owes_stopped_or_its_encoder_and_watched_only_when_finished() {
        let (seen_tx, seen) = channel::<Request>();
        let server = scripted_server(move |request| {
            seen_tx.send(request.clone()).unwrap();
            (204, String::new())
        });
        let (api, _expired) = api_for(&server);
        let no_wait = |_| futures::future::ready(());
        let sent = |route: Route, stopped: Option<(f64, bool)>, played: bool| {
            let mut load = item("a");
            Arc::get_mut(&mut load).unwrap().stream.route = route;
            let teardown = Teardown {
                item: load,
                ended: None,
                stopped,
                played,
            };
            futures::executor::block_on(teardown.run(&api, &no_wait, Duration::ZERO)).unwrap();
            seen.try_iter()
                .map(|request| {
                    let target = request.target.split('?').next().unwrap_or_default();
                    format!("{} {target}", request.method)
                })
                .collect::<Vec<_>>()
        };
        let server_route = Route::Server(Conversion::Video);
        let (stopped, release) = (
            "POST /Sessions/Playing/Stopped",
            "DELETE /Videos/ActiveEncodings",
        );

        // never started: no made-up report, but the server's job is released, twice
        // in case it registered one late
        assert!(sent(Route::DirectPlay, None, false).is_empty());
        assert_eq!(sent(server_route, None, false), [release, release]);
        // started: Stopped, which also ends the job
        assert_eq!(sent(Route::DirectPlay, Some((1., false)), false), [stopped]);
        let mut ended = sent(server_route, Some((1., false)), false);
        ended.sort();
        assert_eq!(ended, [release, stopped]);
        // finished: also marked watched
        assert_eq!(
            sent(Route::DirectPlay, Some((1., false)), true),
            [stopped, "POST /Users/user/PlayedItems/a"]
        );
    }

    #[test]
    fn a_slow_failing_server_keeps_load_order_and_strands_nothing() {
        let (seen_tx, seen) = channel::<Request>();
        let (release, held) = channel::<()>();
        let server = scripted_server(move |request| {
            let first = request.target == "/Sessions/Playing" && request.json()["ItemId"] == "a";
            // the old load's Stopped and the watched request both fail
            let fails = request.target.ends_with("/Stopped") || request.target.contains("Played");
            seen_tx.send(request.clone()).unwrap();
            if first {
                held.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            (if fails { 500 } else { 204 }, String::new())
        });
        let (api, _expired) = api_for(&server);
        let (tx, rx) = mpsc::unbounded();
        let no_wait = |_| futures::future::ready(());
        let sender =
            std::thread::spawn(move || futures::executor::block_on(drain(api, no_wait, rx)));
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();

        tx.unbounded_send(report(Report::Start, "a", 0., false))
            .unwrap();
        assert_eq!(next().target, "/Sessions/Playing");
        let finished = Teardown {
            item: item("a"),
            ended: None,
            stopped: Some((3., false)),
            played: true,
        };
        let mut cancelled = item("cancelled");
        Arc::get_mut(&mut cancelled).unwrap().stream.route = Route::Server(Conversion::Video);
        // everything below waits behind the held Start
        for queued in [
            report(Report::Progress, "a", 1., false),
            report(Report::Progress, "a", 2., false),
            Queued::Teardown(finished, Duration::ZERO),
            Queued::Teardown(Teardown::unopened(cancelled), Duration::ZERO),
            report(Report::Start, "b", 0., false),
            report(Report::Progress, "b", 4., false),
            report(Report::Progress, "b", 5., false),
        ] {
            tx.unbounded_send(queued).unwrap();
        }
        let (done, flushed) = oneshot::channel();
        tx.unbounded_send(Queued::Flushed(done)).unwrap();
        drop(tx);
        assert!(
            seen.recv_timeout(Duration::from_millis(300)).is_err(),
            "one request in flight at a time"
        );
        release.send(()).unwrap();

        futures::executor::block_on(flushed).unwrap();
        sender.join().unwrap();
        let order: Vec<_> = seen
            .try_iter()
            .map(|request| {
                let body = request.json();
                let seconds = body["PositionTicks"].as_i64().map(|t| t / 10_000_000);
                format!("{} {} {seconds:?}", request.method, request.target)
            })
            .collect();
        let release_encoder =
            "DELETE /Videos/ActiveEncodings?deviceId=device&playSessionId=cancelled None";
        assert_eq!(
            order,
            [
                "POST /Sessions/Playing/Stopped Some(3)",
                "POST /Users/user/PlayedItems/a None",
                release_encoder,
                release_encoder,
                "POST /Sessions/Playing Some(0)",
                "POST /Sessions/Playing/Progress Some(5)",
            ]
        );
    }
}
