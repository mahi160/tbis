//! Opt-in playback benchmark, `TBIS_PLAYBACK_BENCH=1`. Logs `bench:` lines: the time
//! from Play, a seek, an Episode switch or a reload to the first video frame handed to
//! the platform for presentation, the decoder and output that frame went through, and
//! each file's stalls and dropped frames. Off, none of this runs and mpv is set up as
//! usual. `docs/playback-benchmark.md` is the protocol; `scripts/bench-summary.sh` the
//! summary.

use super::{Handle, get_string};

use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// What started the wait for a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    /// Player opened for an item.
    Play,
    /// Any absolute or relative seek.
    Seek,
    /// Next or previous Episode, Autoplay included.
    Episode,
    /// Same item restarted: quality change or Retry.
    Reload,
}

impl Action {
    fn name(self) -> &'static str {
        match self {
            Action::Play => "play",
            Action::Seek => "seek",
            Action::Episode => "episode",
            Action::Reload => "reload",
        }
    }
}

/// Shared by the Player (actions), the event thread (through [`FileBench`]) and the
/// render thread (presented frames).
#[derive(Default)]
pub(super) struct Bench(Mutex<Marks>);

impl Bench {
    pub(super) fn from_env() -> Option<Arc<Self>> {
        std::env::var_os("TBIS_PLAYBACK_BENCH")
            .is_some()
            .then(Arc::default)
    }

    fn with<T>(&self, f: impl FnOnce(&mut Marks) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub(super) fn action(&self, action: Action, at: Instant) {
        self.with(|marks| marks.action(action, at));
    }

    /// The action's command failed: no frame will follow.
    pub(super) fn cancel(&self) {
        self.with(|marks| marks.pending = None);
    }

    /// Render thread: a new video frame went to the platform for presentation. Logs
    /// here at most once per action, like the frame stats lines.
    pub(super) fn presented(&self, at: Instant) {
        let measured = self.with(|marks| marks.presented(at));
        log_first_frame(measured);
    }
}

fn log_first_frame(measured: Option<(Action, Duration)>) {
    if let Some((action, elapsed)) = measured {
        crate::log::write(&format!(
            "bench: {} first frame {}",
            action.name(),
            ms(elapsed)
        ));
    }
}

fn ms(d: Duration) -> String {
    format!("{:.1} ms", d.as_secs_f64() * 1000.)
}

/// Whether the server streams the original file or converts it, for the run's record.
pub(super) fn log_route(transcode: bool) {
    let route = if transcode { "transcode" } else { "direct" };
    crate::log::write(&format!("bench: route {route}"));
}

/// The action waiting for its first frame. mpv shows the first frame after a file start
/// or seek before it reports playback restart (it waits for that frame to be drawn), so
/// the frame is the last one presented between the two. When the restart is handled
/// before the render thread records that frame, it is the next one.
#[derive(Default)]
struct Marks {
    pending: Option<Pending>,
}

struct Pending {
    action: Action,
    at: Instant,
    /// mpv started the file or seek this action asked for.
    opened: bool,
    presented: Option<Instant>,
    restarted: bool,
}

impl Marks {
    fn action(&mut self, action: Action, at: Instant) {
        self.pending = Some(Pending {
            action,
            at,
            opened: false,
            presented: None,
            restarted: false,
        });
    }

    /// mpv started a file or a seek: frames shown before it belong to the old position.
    fn opened(&mut self) {
        if let Some(pending) = &mut self.pending {
            pending.opened = true;
            pending.presented = None;
            pending.restarted = false;
        }
    }

    fn restarted(&mut self) -> Option<(Action, Duration)> {
        let pending = self.pending.as_mut().filter(|p| p.opened)?;
        match pending.presented {
            Some(frame) => self.finish(frame),
            None => {
                pending.restarted = true;
                None
            }
        }
    }

    fn presented(&mut self, at: Instant) -> Option<(Action, Duration)> {
        let pending = self.pending.as_mut().filter(|p| p.opened)?;
        if pending.restarted {
            return self.finish(at);
        }
        pending.presented = Some(at);
        None
    }

    /// A file ended. One the action opened ends its wait (a seek past the end); the old
    /// file stopped before an Episode switch or reload does not.
    fn ended(&mut self) {
        if self.pending.as_ref().is_some_and(|p| p.opened) {
            self.pending = None;
        }
    }

    fn finish(&mut self, frame: Instant) -> Option<(Action, Duration)> {
        let pending = self.pending.take()?;
        Some((pending.action, frame.duration_since(pending.at)))
    }
}

/// The event thread's side of the benchmark: the shared marks plus the current file's
/// stalls and dropped frames.
pub(super) struct FileBench {
    marks: Arc<Bench>,
    stats: FileStats,
}

impl FileBench {
    pub(super) fn new(marks: Arc<Bench>) -> Self {
        Self {
            marks,
            stats: FileStats::default(),
        }
    }

    pub(super) fn start_file(&mut self, mpv: Handle) {
        self.marks.with(Marks::opened);
        // the VO outlives a file, and its drop count with it
        let vo_dropped = get_string(mpv, "frame-drop-count").and_then(|n| n.parse().ok());
        self.stats.start(Instant::now(), vo_dropped.unwrap_or(0));
    }

    pub(super) fn seek(&mut self) {
        self.marks.with(Marks::opened);
        self.stats.seek(Instant::now());
    }

    pub(super) fn restart(&mut self, mpv: Handle) {
        let measured = self.marks.with(Marks::restarted);
        log_first_frame(measured);
        if self.stats.restart() {
            log_output(mpv);
        }
    }

    /// mpv's `paused-for-cache`.
    pub(super) fn buffering(&mut self, on: bool) {
        self.stats.buffering(on, Instant::now());
    }

    /// mpv's `frame-drop-count`.
    pub(super) fn vo_dropped(&mut self, count: i64) {
        self.stats.vo_dropped = count;
    }

    /// mpv's `decoder-frame-drop-count`, per file.
    pub(super) fn decoder_dropped(&mut self, count: i64) {
        self.stats.decoder_dropped = count;
    }

    pub(super) fn end_file(&mut self) {
        self.marks.with(Marks::ended);
        crate::log::write(&self.stats.end(Instant::now()));
    }
}

/// What the file's first frame actually went through: source, decoder, renderer output
/// and audio.
fn log_output(mpv: Handle) {
    let get = |name: &str| get_string(mpv, name).unwrap_or_else(|| "?".into());
    crate::log::write(&format!(
        "bench: output | {} {} {}x{} {} {} {} | hwdec {} | out {} {} | audio {} via {}",
        get("file-format"),
        get("video-format"),
        get("video-params/w"),
        get("video-params/h"),
        get("video-params/pixelformat"),
        get("video-params/primaries"),
        get("video-params/gamma"),
        get("hwdec-current"),
        get("video-out-params/pixelformat"),
        get("video-out-params/gamma"),
        get("audio-codec-name"),
        get("current-ao"),
    ));
}

/// One file's stalls and dropped frames.
#[derive(Default)]
struct FileStats {
    /// Between a playback restart and the next file start or seek: buffering here is a
    /// stall, not part of a start or seek.
    playing: bool,
    restarted: bool,
    stall_since: Option<Instant>,
    stalls: u32,
    stalled: Duration,
    vo_dropped_before: i64,
    vo_dropped: i64,
    decoder_dropped: i64,
}

impl FileStats {
    fn start(&mut self, at: Instant, vo_dropped: i64) {
        self.end_stall(at);
        *self = Self {
            vo_dropped_before: vo_dropped,
            vo_dropped,
            ..Self::default()
        };
    }

    fn seek(&mut self, at: Instant) {
        self.end_stall(at);
        self.playing = false;
    }

    /// Returns whether this is the file's first restart.
    fn restart(&mut self) -> bool {
        self.playing = true;
        !std::mem::replace(&mut self.restarted, true)
    }

    fn buffering(&mut self, on: bool, at: Instant) {
        if !on {
            self.end_stall(at);
        } else if self.playing && self.stall_since.is_none() {
            self.stall_since = Some(at);
        }
    }

    fn end_stall(&mut self, at: Instant) {
        if let Some(since) = self.stall_since.take() {
            let stall = at.duration_since(since);
            self.stalls += 1;
            self.stalled += stall;
            crate::log::write(&format!("bench: stall {}", ms(stall)));
        }
    }

    /// Closes any open stall; the file's totals as a log line.
    fn end(&mut self, at: Instant) -> String {
        self.end_stall(at);
        format!(
            "bench: file end | stalls {} total {} | dropped vo {} decoder {}",
            self.stalls,
            ms(self.stalled),
            self.vo_dropped - self.vo_dropped_before,
            self.decoder_dropped,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, FileStats, Marks};
    use std::time::{Duration, Instant};

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn the_frame_mpv_waited_for_before_restart_is_the_first_frame() {
        let t = Instant::now();
        let mut marks = Marks::default();
        marks.action(Action::Play, t);
        // old file's frame before mpv starts the new one does not count
        assert_eq!(marks.presented(t + ms(10)), None);
        marks.opened();
        assert_eq!(marks.presented(t + ms(300)), None);
        assert_eq!(marks.restarted(), Some((Action::Play, ms(300))));
        // measured once
        assert_eq!(marks.presented(t + ms(340)), None);
        assert_eq!(marks.restarted(), None);
    }

    #[test]
    fn a_restart_seen_before_its_frame_is_recorded_takes_the_next_frame() {
        let t = Instant::now();
        let mut marks = Marks::default();
        marks.action(Action::Seek, t);
        marks.opened();
        assert_eq!(marks.restarted(), None);
        assert_eq!(marks.presented(t + ms(120)), Some((Action::Seek, ms(120))));
    }

    #[test]
    fn a_restart_without_its_file_start_or_seek_measures_nothing() {
        let t = Instant::now();
        let mut marks = Marks::default();
        assert_eq!(marks.restarted(), None);
        marks.action(Action::Episode, t);
        assert_eq!(marks.presented(t + ms(5)), None);
        assert_eq!(marks.restarted(), None);
        assert_eq!(marks.presented(t + ms(6)), None);
        // a later action replaces it, timed from its own press
        marks.action(Action::Seek, t + ms(50));
        marks.opened();
        assert_eq!(marks.presented(t + ms(90)), None);
        assert_eq!(marks.restarted(), Some((Action::Seek, ms(40))));
    }

    #[test]
    fn a_seek_that_ends_the_file_is_not_measured_by_the_next_file() {
        let t = Instant::now();
        let mut marks = Marks::default();
        marks.action(Action::Seek, t);
        marks.opened();
        marks.ended();
        // the next file, loaded without an action of its own
        marks.opened();
        assert_eq!(marks.presented(t + ms(900)), None);
        assert_eq!(marks.restarted(), None);
    }

    #[test]
    fn an_episode_switch_survives_the_old_file_ending() {
        let t = Instant::now();
        let mut marks = Marks::default();
        marks.action(Action::Episode, t);
        marks.ended(); // the stop before the next Episode's playback info arrives
        marks.opened();
        assert_eq!(marks.presented(t + ms(700)), None);
        assert_eq!(marks.restarted(), Some((Action::Episode, ms(700))));
    }

    #[test]
    fn only_buffering_during_playback_counts_as_a_stall() {
        let t = Instant::now();
        let mut stats = FileStats::default();
        stats.start(t, 7); // the VO dropped 7 frames during earlier files
        // buffering while the file opens is the start, not a stall
        stats.buffering(true, t);
        assert!(stats.restart());
        stats.buffering(false, t + ms(10));
        stats.buffering(true, t + ms(100));
        stats.buffering(false, t + ms(350));
        // a seek ends the stall it interrupts, and its own buffering is the seek's
        stats.buffering(true, t + ms(400));
        stats.seek(t + ms(450));
        stats.buffering(true, t + ms(460));
        assert!(!stats.restart());
        stats.buffering(false, t + ms(500));
        stats.vo_dropped = 10;
        stats.decoder_dropped = 1;
        assert_eq!(
            stats.end(t + ms(600)),
            "bench: file end | stalls 2 total 300.0 ms | dropped vo 3 decoder 1"
        );
        stats.start(t + ms(700), 10);
        assert!(stats.restart());
    }
}
