//! In-process libmpv (ADR-0001). This file holds the part shared by every platform
//! module: mpv handle, options and commands; `events` runs the event thread and `render`
//! the loop driving mpv's render API. `platform::video` supplies the on-screen surface and the
//! present side of a frame; it calls back into the `create_*_render_context` and `render_*`
//! functions here (Direct3D 11 on Windows, OpenGL elsewhere).

mod bench;
mod events;
mod frame_stats;
mod node;
mod render;
mod user_config;

use crate::platform::video;
pub use bench::Action as BenchAction;
use bench::{Bench, FileBench};
use events::event_thread;
pub use render::Phases;
use render::{Waker, render_thread};
use user_config::user_config_dir;
pub use user_config::{SaveError, save_user_config, user_config, user_config_path};

use std::ffi::{CStr, CString, c_void};
use std::os::raw::{c_char, c_int};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Instant;

use futures::channel::{mpsc::UnboundedSender, oneshot};
use libmpv_sys::*;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};

/// Where the video goes: device pixels, plus the window's scale for platforms whose
/// compositor wants the logical size too.
#[derive(Clone, Copy, PartialEq, Default)]
pub struct Extent {
    pub width: i32,
    pub height: i32,
    pub scale: f32,
}

/// What mpv reports: player-wide, or tied to the playback load (`Mpv::load`'s id) it
/// came from, so a late event from a replaced file can be told apart.
pub enum MpvEvent {
    Player(PlayerEvent),
    File { load: i64, event: FileEvent },
}

impl MpvEvent {
    /// Whether the Player, whose current load is `load`, should act on it.
    pub fn is_current(&self, load: Option<i64>) -> bool {
        match self {
            Self::Player(_) => true,
            Self::File { load: from, .. } => load == Some(*from),
        }
    }
}

/// Not tied to any file.
pub enum PlayerEvent {
    /// 0–100.
    Volume(f64),
    Mute(bool),
    /// Video can no longer be drawn; the render thread has stopped.
    RenderFailed(String),
}

/// Belongs to one playback load.
pub enum FileEvent {
    TimePos(f64),
    Duration(f64),
    Pause(bool),
    /// mpv's `core-idle`: not advancing (paused, buffering, seeking, opening).
    CoreIdle(bool),
    FileLoaded,
    EndFile(EndReason),
    /// Reading the stream logged a warning or error. Also sent for hiccups mpv
    /// recovers from; a stream it gives up on can still end as `EndReason::Eof`.
    ReadFailed,
    /// Audio and subtitle tracks of the current file.
    Tracks(Vec<Track>),
    SubtitleAdded(SubAdd, Result<(), String>),
    /// A seek began, the player's own or the resume jump.
    Seek,
    /// Playback ran out of data and is waiting for more.
    Stalled,
}

/// What a `sub-add` was for, so its reply is credited to that and nothing else.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SubAdd {
    /// One of the file's external subtitles, added as it loaded.
    Sidecar,
    /// The player's own fetch of a conversion's track, by request number (from 1).
    Fetched(u32),
}

impl SubAdd {
    /// The command's reply userdata: the load it was for, and what it was.
    fn userdata(self, load: i64) -> u64 {
        let request = match self {
            Self::Sidecar => 0,
            Self::Fetched(request) => request,
        };
        (load as u64) << 32 | u64::from(request)
    }

    pub(super) fn from_userdata(userdata: u64) -> (i64, Self) {
        let add = match userdata as u32 {
            0 => Self::Sidecar,
            request => Self::Fetched(request),
        };
        ((userdata >> 32) as i64, add)
    }
}

/// Why a file ended, read from mpv's end reason and the file's own log lines.
#[derive(Debug, PartialEq)]
pub enum EndReason {
    /// Played to its end.
    Eof,
    /// Stopped or replaced.
    Stopped,
    Failed(String),
    /// The server closed the connection before the file opened; worth one retry.
    TransportLost,
    /// Reached end of file, but the demuxer saw the file cut short.
    Incomplete,
}

#[derive(Clone, Copy, PartialEq)]
pub enum TrackKind {
    Audio,
    Subtitle,
}

impl TrackKind {
    fn property(self) -> &'static str {
        match self {
            TrackKind::Audio => "aid",
            TrackKind::Subtitle => "sid",
        }
    }
}

#[derive(Clone)]
pub struct Track {
    /// mpv's own track id for `aid`/`sid`.
    pub id: i64,
    pub kind: TrackKind,
    pub label: String,
    pub title: Option<String>,
    /// Primary selection (`aid`/`sid`).
    pub selected: bool,
    /// Selected as the secondary subtitle (`secondary-sid`); never also `selected`.
    pub secondary: bool,
    /// Raw language code (container tag, or the `sub-add` lang for an external
    /// subtitle); for matching a remembered language pref, separately from `label`.
    pub lang: Option<String>,
    /// URL or path an external (`sub-add`) track was loaded from.
    pub external: Option<String>,
    /// Stream index within the file mpv opened (`ff-index`), for an embedded track.
    pub ff_index: Option<i64>,
}

/// Sets the video's size without borrowing `Mpv`.
#[derive(Clone)]
pub struct VideoSize {
    size: Arc<Mutex<Extent>>,
    waker: Arc<Waker>,
}

impl VideoSize {
    /// Video size in device pixels, and the window scale it was derived with.
    /// Wakes the render thread only when the size actually changed.
    pub fn set(&self, width: i32, height: i32, scale: f32) {
        let extent = Extent {
            width,
            height,
            scale,
        };
        let mut size = self.size.lock().unwrap_or_else(PoisonError::into_inner);
        if *size == extent {
            return;
        }
        *size = extent;
        drop(size);
        self.waker.notify();
    }
}

/// The options that make mpv render for the HDR target (ADR-0008): linear light in
/// Display P3 up to `peak` nits, undithered.
fn edr_options(peak: f64) -> [(&'static str, String); 4] {
    [
        ("target-trc", "linear".into()),
        ("target-prim", "display-p3".into()),
        ("target-peak", format!("{peak:.0}")),
        ("dither-depth", "no".into()),
    ]
}

/// Tone-mapping for an sRGB surface: the options in `restore` with the sRGB curve, as
/// mpv's own gamma 2.2 lifts shadows there.
fn sdr_options(restore: &[(&'static str, String); 4]) -> [(&'static str, String); 4] {
    let mut options = restore.clone();
    options[0].1 = "srgb".into();
    options
}

/// What `follow_display` changed for an HDR file.
struct HdrOutput {
    /// The HDR target's peak in nits; `None` while tone-mapping to SDR.
    peak: Option<f64>,
    /// The options as they were, to put back for SDR.
    restore: [(&'static str, String); 4],
}

#[derive(Default)]
struct FileEnds {
    last: Option<i64>,
    waiters: std::collections::HashMap<i64, oneshot::Sender<()>>,
}

pub struct Mpv {
    handle: Handle,
    file_ends: Arc<Mutex<FileEnds>>,
    surface: Option<video::Surface>,
    size: Arc<Mutex<Extent>>,
    waker: Arc<Waker>,
    stop: Arc<AtomicBool>,
    events: Option<JoinHandle<()>>,
    render: Option<JoinHandle<()>>,
    hdr: Option<HdrOutput>,
    /// What `display-fps-override` was last set to here; 0 is mpv's own default.
    refresh_rate: f64,
    /// The video changed windows (Picture-in-Picture). macOS may then stop pacing its
    /// frames, and display sync would draw unthrottled, so audio timing takes over.
    moved: bool,
    /// `TBIS_PLAYBACK_BENCH` only.
    bench: Option<Arc<Bench>>,
}

impl Mpv {
    /// Must run on the main thread. `auth_header` goes on every HTTP request mpv makes.
    /// `defaults`: options from tbis Settings, set before the user's mpv.conf loads so
    /// mpv.conf overrides them.
    pub fn new(
        window: &(impl HasWindowHandle + HasDisplayHandle),
        auth_header: &str,
        defaults: &[(&str, String)],
        events: UnboundedSender<MpvEvent>,
    ) -> Result<Self, String> {
        let handle = Handle(unsafe { mpv_create() });
        if handle.0.is_null() {
            return Err("mpv_create failed".into());
        }
        let bench = Bench::from_env();
        if let Err(err) = handle.init(auth_header, defaults, bench.is_some()) {
            unsafe { mpv_terminate_destroy(handle.0) };
            return Err(err);
        }
        let (surface, renderer) = match video::Surface::attach(window) {
            Ok(parts) => parts,
            Err(err) => {
                crate::log::write(&format!("video surface attachment failed: {err}"));
                unsafe { mpv_terminate_destroy(handle.0) };
                return Err(err);
            }
        };

        let size = Arc::new(Mutex::new(Extent::default()));
        let waker = Arc::new(Waker::default());
        let stop = Arc::new(AtomicBool::new(false));

        let (ready_tx, ready_rx) = mpsc::channel();
        let render = {
            let video = VideoSize {
                size: size.clone(),
                waker: waker.clone(),
            };
            let (stop, events, bench) = (stop.clone(), events.clone(), bench.clone());
            std::thread::spawn(move || {
                render_thread(handle, renderer, video, stop, ready_tx, events, bench)
            })
        };
        let file_ends = Arc::new(Mutex::new(FileEnds::default()));
        let events = {
            let (stop, bench) = (stop.clone(), bench.clone().map(FileBench::new));
            let secrets = crate::log::header_secrets(auth_header);
            let file_ends = file_ends.clone();
            std::thread::spawn(move || {
                event_thread(handle, stop, events, secrets, bench, file_ends)
            })
        };

        let this = Self {
            handle,
            file_ends,
            surface: Some(surface),
            size,
            waker,
            stop,
            events: Some(events),
            render: Some(render),
            hdr: None,
            refresh_rate: 0.,
            moved: false,
            bench,
        };
        // on Err, drop tears everything down in order
        ready_rx
            .recv()
            .unwrap_or_else(|_| Err("render thread died".into()))
            .map(|()| this)
    }

    /// Replaces current file; starts at `start_seconds`.
    pub fn load(&self, url: &str, start_seconds: f64) -> Result<i64, String> {
        let start = if start_seconds > 0.0 {
            format!("{start_seconds}")
        } else {
            "none".into()
        };
        self.handle.set_property("start", &start)?;
        self.handle.command(&["loadfile", url, "replace"])?;
        get_string(self.handle, "playlist/0/id")
            .and_then(|id| id.parse().ok())
            .ok_or_else(|| "mpv: cannot identify loaded playlist entry".into())
    }

    /// Ends current file; mpv goes idle until next load.
    pub fn stop(&self) -> Result<(), String> {
        self.handle.command(&["stop"])
    }

    /// Subscribe before sending stop so the event thread can acknowledge teardown.
    pub fn file_ended(&self, load: i64) -> oneshot::Receiver<()> {
        let (tx, rx) = oneshot::channel();
        let mut ends = self
            .file_ends
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        ends.waiters.retain(|_, tx| !tx.is_canceled());
        if ends.last == Some(load) {
            let _ = tx.send(());
        } else {
            ends.waiters.insert(load, tx);
        }
        rx
    }

    pub fn set_pause(&self, pause: bool) -> Result<(), String> {
        self.handle.set_property("pause", yes_no(pause))
    }

    /// Starts timing `action`, pressed `at`, to its first presented frame; benchmark only.
    pub fn bench_action(&self, action: BenchAction, at: Instant) {
        if let Some(bench) = &self.bench {
            bench.action(action, at);
        }
    }

    /// Logs the server's route for the item about to load; benchmark only.
    pub fn bench_route(&self, route: &str) {
        if self.bench.is_some() {
            bench::log_route(route);
        }
    }

    pub fn seek(&self, seconds: f64) -> Result<(), String> {
        self.timed_seek(seconds, "absolute")
    }

    pub fn seek_by(&self, seconds: f64) -> Result<(), String> {
        self.timed_seek(seconds, "relative")
    }

    fn timed_seek(&self, seconds: f64, mode: &str) -> Result<(), String> {
        self.bench_action(BenchAction::Seek, Instant::now());
        let result = self.handle.command(&["seek", &format!("{seconds}"), mode]);
        if let (Err(_), Some(bench)) = (&result, &self.bench) {
            bench.cancel();
        }
        result
    }

    pub fn frame_step(&self, forward: bool) -> Result<(), String> {
        self.handle.command(&[if forward {
            "frame-step"
        } else {
            "frame-back-step"
        }])
    }

    /// 0–100.
    pub fn set_volume(&self, volume: f64) -> Result<(), String> {
        self.handle
            .set_property("volume", &format!("{}", volume.clamp(0., 100.)))
    }

    /// Playback rate; 1 is normal.
    pub fn set_speed(&self, speed: f64) -> Result<(), String> {
        self.handle.set_property("speed", &format!("{speed}"))
    }

    pub fn set_mute(&self, mute: bool) -> Result<(), String> {
        self.handle.set_property("mute", yes_no(mute))
    }

    /// `None` turns the track type off.
    pub fn select_track(&self, kind: TrackKind, id: Option<i64>) -> Result<(), String> {
        let value = id.map_or("no".to_string(), |id| id.to_string());
        self.handle.set_property(kind.property(), &value)
    }

    /// Second subtitle shown alongside the primary; `None` turns it off.
    pub fn select_secondary_subtitle(&self, id: Option<i64>) -> Result<(), String> {
        let value = id.map_or("no".to_string(), |id| id.to_string());
        self.handle.set_property("secondary-sid", &value)
    }

    /// Shows the video in `window` instead (Picture-in-Picture); playback carries on.
    /// Must run on the main thread.
    pub fn move_to(
        &mut self,
        window: &(impl HasWindowHandle + HasDisplayHandle),
    ) -> Result<(), String> {
        let surface = self.surface.as_mut().ok_or("no video surface")?;
        surface.move_to(window)?;
        self.moved = true;
        self.follow_refresh();
        self.waker.notify();
        Ok(())
    }

    /// Tells mpv the refresh rate to time frames to (`video-sync`), which it cannot
    /// find out through the render API.
    fn follow_refresh(&mut self) {
        let rate = match &self.surface {
            Some(surface) if !self.moved => surface.refresh_rate(),
            _ => 0.,
        };
        if rate == self.refresh_rate {
            return;
        }
        // one the user set is theirs to keep
        if self.refresh_rate == 0.
            && (self.number("display-fps-override")).is_some_and(|fps| fps > 0.)
        {
            return;
        }
        self.refresh_rate = rate;
        self.apply(&[("display-fps-override", rate.to_string())]);
    }

    /// Matches the output to the display: frame timing to its refresh rate, and an HDR
    /// file sent as HDR where it can show it, else tone-mapped for the SDR surface. Main
    /// thread; call again as the file or the display changes. Returns whether HDR output
    /// just went on or off.
    pub fn follow_display(&mut self) -> bool {
        self.follow_refresh();
        let hdr_file = matches!(
            self.property("video-params/gamma").as_deref(),
            Some("pq" | "hlg")
        )
            // a target the user chose (mpv.conf, Settings) is theirs to keep
            && (self.hdr.is_some() || self.property("target-trc").as_deref() == Some("auto"));
        let peak = self.surface.as_mut().and_then(|s| s.set_hdr(hdr_file));
        let was_output = self.hdr_output();
        if !hdr_file {
            if let Some(hdr) = self.hdr.take() {
                self.apply(&hdr.restore);
            }
            return was_output;
        }
        match (self.hdr.as_ref().map(|hdr| hdr.peak), peak) {
            (Some(None), None) => return false,
            // small moves of the headroom aren't worth a new tone-mapping curve
            (Some(Some(old)), Some(new)) if (new - old).abs() <= old * 0.05 => return false,
            _ => {}
        }
        let restore = self.hdr.take().map_or_else(
            || {
                edr_options(0.)
                    .map(|(name, _)| (name, self.property(name).unwrap_or_else(|| "auto".into())))
            },
            |hdr| hdr.restore,
        );
        match peak {
            Some(peak) => self.apply(&edr_options(peak)),
            None => self.apply(&sdr_options(&restore)),
        }
        self.hdr = Some(HdrOutput { peak, restore });
        was_output != peak.is_some()
    }

    /// Whether the video is going to the screen as HDR.
    pub fn hdr_output(&self) -> bool {
        self.hdr.as_ref().is_some_and(|hdr| hdr.peak.is_some())
    }

    fn apply(&self, options: &[(&str, String)]) {
        for (name, value) in options {
            if let Err(error) = self.handle.set_property(name, value) {
                crate::log::write(&error);
            }
        }
        self.waker.notify();
    }

    /// Handle that sizes the video; whichever window shows it owns one.
    pub fn video_size(&self) -> VideoSize {
        VideoSize {
            size: self.size.clone(),
            waker: self.waker.clone(),
        }
    }

    /// Loads an external (sidecar) text subtitle not muxed into the file mpv opened.
    /// Deferred by the caller to `FileLoaded`: issued before the core opens a file,
    /// `sub-add` has no current file to attach the track to.
    pub fn add_subtitle(
        &self,
        url: &str,
        title: &str,
        lang: &str,
        select: bool,
        load: i64,
        purpose: SubAdd,
    ) -> Result<(), String> {
        let flag = if select { "select" } else { "auto" };
        // async: sub-add downloads url; sync call froze UI on slow server. The reply's
        // userdata says what it was for, so the event thread can tie it up unaided.
        self.handle
            .command_async(purpose.userdata(load), &["sub-add", url, flag, title, lang])
    }

    /// Nudges audio timing by `delta` seconds.
    pub fn adjust_audio_delay(&self, delta: f64) -> Result<(), String> {
        self.handle
            .command(&["add", "audio-delay", &format!("{delta}")])
    }
}

impl Mpv {
    /// Current frame with subtitles, at video resolution, to `path` (format from extension).
    pub fn screenshot(&self, path: &str) -> Result<(), String> {
        let edr = self
            .hdr
            .as_ref()
            .and_then(|hdr| Some((hdr.peak?, &hdr.restore)));
        if let Some((_, restore)) = edr {
            // mpv captures with the output options, which give linear light right now.
            // The screen keeps its HDR frame while they are swapped.
            self.waker.hold(true);
            self.apply(&sdr_options(restore));
        }
        let taken = self
            .handle
            .command(&["screenshot-to-file", path, "subtitles"]);
        if let Some((peak, _)) = edr {
            self.apply(&edr_options(peak));
            self.waker.hold(false);
        }
        taken
    }

    /// Sets any property by name from its string form, e.g. `sub-scale` = `1.25`.
    pub fn set_property(&self, name: &str, value: &str) -> Result<(), String> {
        self.handle.set_property(name, value)
    }

    /// Any property as mpv formats it (e.g. `video-codec`); `None` while unavailable.
    pub fn property(&self, name: &str) -> Option<String> {
        get_string(self.handle, name)
    }

    /// `property`, leaving out an empty value.
    pub fn text(&self, name: &str) -> Option<String> {
        self.property(name).filter(|v| !v.is_empty())
    }

    /// A numeric property; `None` while unavailable.
    pub fn number(&self, name: &str) -> Option<f64> {
        self.property(name)?.parse().ok()
    }
}

/// mpv's yes/no spelling for a bool property.
fn yes_no(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

#[cfg(target_os = "windows")]
pub(crate) fn self_test() -> Result<(), String> {
    let handle = Handle(unsafe { mpv_create() });
    if handle.0.is_null() {
        return Err("self-test: mpv_create failed".into());
    }
    let result = (|| {
        unsafe {
            check(
                mpv_set_option_string(handle.0, c"config".as_ptr(), c"no".as_ptr()),
                "config",
            )?;
            check(
                mpv_set_option_string(handle.0, c"terminal".as_ptr(), c"no".as_ptr()),
                "terminal",
            )?;
            check(mpv_initialize(handle.0), "self-test mpv_initialize")?;
        }
        let version = get_string(handle, "mpv-version").ok_or("self-test: missing mpv version")?;
        video::check_renderer(handle)?;
        crate::log::write(&format!(
            "self-test: {version}; client API={:#x}; D3D11 render API works (WARP, not a GPU test)",
            unsafe { mpv_client_api_version() }
        ));
        Ok(())
    })();
    unsafe { mpv_terminate_destroy(handle.0) };
    result
}

impl Drop for Mpv {
    fn drop(&mut self) {
        let decoder = get_string(self.handle, "hwdec-current");
        let decoder = decoder.as_deref().unwrap_or("unknown");
        let dropped =
            get_string(self.handle, "frame-drop-count").and_then(|value| value.parse::<u64>().ok());
        let decoder_dropped = get_string(self.handle, "decoder-frame-drop-count")
            .and_then(|value| value.parse::<u64>().ok());
        crate::log::write(&format!(
            "player session closed: decoder={decoder}, VO frames dropped={dropped:?}, decoder frames dropped={decoder_dropped:?}"
        ));
        self.stop.store(true, Ordering::SeqCst);
        unsafe { mpv_wakeup(self.handle.0) };
        self.waker.notify();
        if let Some(thread) = self.events.take() {
            let _ = thread.join();
        }
        // render thread frees render context; must precede mpv_terminate_destroy
        if let Some(thread) = self.render.take() {
            let _ = thread.join();
        }
        self.surface = None;
        unsafe { mpv_terminate_destroy(self.handle.0) };
    }
}

/// Read-ahead buffer for streaming from the server: rides out network hiccups and makes short back-seeks instant. Capped so a long
/// 4K remux can't grow memory unbounded. Read-ahead stops at 60 s, so low-bitrate
/// streams stay well under the cap.
const CACHE_OPTIONS: [(&str, &str); 4] = [
    ("cache", "yes"),
    ("demuxer-max-bytes", "400MiB"),
    ("demuxer-max-back-bytes", "100MiB"),
    // with cache on, mpv's huge default cache-secs overrides demuxer-readahead-secs
    ("cache-secs", "60"),
];

/// Options the in-window video path depends on (ADR-0001: libmpv render API, our
/// own controls and keys); a user mpv.conf may not change them.
const EMBEDDING: [(&str, &str); 4] = [
    ("vo", "libmpv"),
    ("terminal", "no"),
    ("input-default-bindings", "no"),
    ("input-vo-keyboard", "no"),
];

/// Part of `EMBEDDING` where it exists: libmpv built without Lua (Windows bundle) has no
/// OSC, hence no `osc` option.
const NO_OSC: (&str, &str) = ("osc", "no");

#[derive(Clone, Copy)]
pub(crate) struct Handle(*mut mpv_handle);

// mpv client API is thread-safe; Mpv::drop joins every thread before destroying handle
unsafe impl Send for Handle {}

impl Handle {
    fn init(
        self,
        auth_header: &str,
        defaults: &[(&str, String)],
        bench: bool,
    ) -> Result<(), String> {
        let user_config = user_config_dir();
        let mut options: Vec<(&str, String)> = EMBEDDING
            .iter()
            .map(|(name, value)| (*name, value.to_string()))
            .collect();
        options.extend(defaults.iter().map(|(name, value)| (*name, value.clone())));
        options.extend([
            ("hwdec", video::HWDEC.to_string()),
            ("ytdl", "no".to_string()), // plain Jellyfin URLs; skip youtube-dl hook
            ("sub-font", crate::fonts::FAMILY.to_string()),
            // HDR frames would otherwise give 16-bit PNGs: five times the size, and
            // slower to write while the player waits
            ("screenshot-high-bit-depth", "no".to_string()),
        ]);
        if let Some(dir) = &user_config {
            options.push(("config-dir", dir.to_string_lossy().into_owned()));
            options.push(("config", "yes".to_string()));
        }
        options.extend(CACHE_OPTIONS.map(|(name, value)| (name, value.to_string())));
        if let Some(dir) = crate::fonts::extract_dir() {
            options.push(("sub-fonts-dir", dir.to_string_lossy().into_owned()));
        }
        for (name, value) in &options {
            if !self.set_option_if_known(name, value)? {
                crate::log::write(&format!("mpv: this libmpv has no {name} option"));
            }
        }
        let has_osc = self.set_option_if_known(NO_OSC.0, NO_OSC.1)?;
        unsafe {
            // info: decoder, hwdec and audio-output choices, needed to diagnose a failed start
            mpv_request_log_messages(self.0, c"info".as_ptr());
            check(mpv_initialize(self.0), "mpv_initialize")?;
        }
        // mpv.conf loads during initialize, over the options above; take these back
        if user_config.is_some() {
            for (name, value) in EMBEDDING.into_iter().chain(has_osc.then_some(NO_OSC)) {
                if let Err(err) = self.set_property(name, value) {
                    crate::log::write(&format!(
                        "mpv: re-applying {name} over user mpv.conf failed: {err}"
                    ));
                }
            }
        }
        // change-list: one verbatim item; plain option would split header on its commas
        let header = format!("Authorization: {auth_header}");
        self.command(&["change-list", "http-header-fields", "append", &header])?;
        // no payload for track-list: tracks are re-read as one node on change.
        // hwdec-current is known only once the decoder is up; first thing any stutter
        // report needs.
        let bench_properties = [
            ("frame-drop-count", mpv_format_MPV_FORMAT_INT64),
            ("decoder-frame-drop-count", mpv_format_MPV_FORMAT_INT64),
        ];
        let bench_properties = bench_properties.iter().filter(|_| bench).copied();
        for (name, format) in [
            ("time-pos", mpv_format_MPV_FORMAT_DOUBLE),
            ("duration", mpv_format_MPV_FORMAT_DOUBLE),
            ("pause", mpv_format_MPV_FORMAT_FLAG),
            ("core-idle", mpv_format_MPV_FORMAT_FLAG),
            ("paused-for-cache", mpv_format_MPV_FORMAT_FLAG),
            ("volume", mpv_format_MPV_FORMAT_DOUBLE),
            ("mute", mpv_format_MPV_FORMAT_FLAG),
            ("track-list", mpv_format_MPV_FORMAT_NONE),
            ("hwdec-current", mpv_format_MPV_FORMAT_STRING),
        ]
        .into_iter()
        .chain(bench_properties)
        {
            let name = CString::new(name).map_err(|e| e.to_string())?;
            unsafe { mpv_observe_property(self.0, 0, name.as_ptr(), format) };
        }
        Ok(())
    }

    fn command(self, args: &[&str]) -> Result<(), String> {
        let args = c_args(args)?;
        let mut ptrs = c_ptrs(&args);
        unsafe { check(mpv_command(self.0, ptrs.as_mut_ptr()), "mpv_command") }
    }

    /// Returns once queued; the result arrives as `MPV_EVENT_COMMAND_REPLY` with `userdata`
    /// on the event thread.
    fn command_async(self, userdata: u64, args: &[&str]) -> Result<(), String> {
        let args = c_args(args)?;
        let mut ptrs = c_ptrs(&args);
        unsafe {
            check(
                mpv_command_async(self.0, userdata, ptrs.as_mut_ptr()),
                "mpv_command_async",
            )
        }
    }

    /// mpv's status code, for the caller to `check`; before `mpv_initialize` only.
    fn set_option(self, name: &str, value: &str) -> Result<c_int, String> {
        let (n, v) = cstrings(name, value)?;
        Ok(unsafe { mpv_set_option_string(self.0, n.as_ptr(), v.as_ptr()) })
    }

    /// Sets a startup option, or says `false` when this libmpv doesn't have it: a
    /// distribution's can be older than an option (Linux), and that mustn't end playback.
    fn set_option_if_known(self, name: &str, value: &str) -> Result<bool, String> {
        let rc = self.set_option(name, value)?;
        if rc == mpv_error_MPV_ERROR_OPTION_NOT_FOUND {
            return Ok(false);
        }
        check(rc, name).map(|()| true)
    }

    fn set_property(self, name: &str, value: &str) -> Result<(), String> {
        let (n, v) = cstrings(name, value)?;
        unsafe {
            check(
                mpv_set_property_string(self.0, n.as_ptr(), v.as_ptr()),
                name,
            )
        }
    }
}

fn c_args(args: &[&str]) -> Result<Vec<CString>, String> {
    args.iter()
        .map(|a| CString::new(*a).map_err(|e| e.to_string()))
        .collect()
}

/// Null-terminated argv borrowing `args`.
fn c_ptrs(args: &[CString]) -> Vec<*const c_char> {
    let mut ptrs: Vec<*const c_char> = args.iter().map(|a| a.as_ptr()).collect();
    ptrs.push(std::ptr::null());
    ptrs
}

fn cstrings(a: &str, b: &str) -> Result<(CString, CString), String> {
    Ok((
        CString::new(a).map_err(|e| e.to_string())?,
        CString::new(b).map_err(|e| e.to_string())?,
    ))
}

fn check(rc: c_int, what: &str) -> Result<(), String> {
    if rc < 0 {
        let msg = unsafe { CStr::from_ptr(mpv_error_string(rc)) }.to_string_lossy();
        return Err(format!("mpv {what}: {msg} ({rc})"));
    }
    Ok(())
}

fn get_string(mpv: Handle, name: &str) -> Option<String> {
    let name = CString::new(name).ok()?;
    let value = unsafe { mpv_get_property_string(mpv.0, name.as_ptr()) };
    if value.is_null() {
        return None;
    }
    let text = unsafe { CStr::from_ptr(value) }
        .to_string_lossy()
        .into_owned();
    unsafe { mpv_free(value as *mut c_void) };
    Some(text)
}

#[cfg(not(target_os = "windows"))]
pub(crate) type GetProcAddress = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;

/// Display connection hardware-decode interop needs on X11/Wayland: the render param
/// (`MPV_RENDER_PARAM_WL_DISPLAY` / `_X11_DISPLAY`) and the native pointer. `None` elsewhere.
#[cfg(not(target_os = "windows"))]
pub(crate) type NativeDisplay = Option<(mpv_render_param_type, *mut c_void)>;

/// mpv render context for the OpenGL API, created with the platform's GL context current.
#[cfg(not(target_os = "windows"))]
pub(crate) fn create_gl_render_context(
    mpv: Handle,
    get_proc_address: GetProcAddress,
    native_display: NativeDisplay,
) -> Result<*mut mpv_render_context, String> {
    let mut init = mpv_opengl_init_params {
        get_proc_address: Some(get_proc_address),
        get_proc_address_ctx: std::ptr::null_mut(),
        extra_exts: std::ptr::null(),
    };
    let init = param(
        mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_INIT_PARAMS,
        &mut init as *mut _ as *mut c_void,
    );
    let display = native_display.map(|(kind, display)| param(kind, display));
    create_render_context(mpv, c"opengl", init, display)
}

// render_d3d11.h (mpv 0.42), newer than libmpv-sys's bindings
#[cfg(target_os = "windows")]
const MPV_RENDER_PARAM_D3D11_INIT_PARAMS: mpv_render_param_type = 21;
#[cfg(target_os = "windows")]
const MPV_RENDER_PARAM_D3D11_FBO: mpv_render_param_type = 22;

#[cfg(target_os = "windows")]
#[repr(C)]
struct D3d11InitParams {
    device: *mut c_void,
}

#[cfg(target_os = "windows")]
#[repr(C)]
struct D3d11Fbo {
    tex: *mut c_void,
}

/// mpv render context for the Direct3D 11 API, drawing and decoding on `device`
/// (an `ID3D11Device`, to which mpv takes its own reference).
#[cfg(target_os = "windows")]
pub(crate) fn create_d3d11_render_context(
    mpv: Handle,
    device: *mut c_void,
) -> Result<*mut mpv_render_context, String> {
    let mut init = D3d11InitParams { device };
    let init = param(
        MPV_RENDER_PARAM_D3D11_INIT_PARAMS,
        &mut init as *mut _ as *mut c_void,
    );
    create_render_context(mpv, c"d3d11", init, None)
}

/// `init` and `extra` point into the caller's frame; mpv reads them only during the call.
/// The renderer is left to mpv: `gpu-next` from 0.43 where it starts, else `gpu`.
fn create_render_context(
    mpv: Handle,
    api: &CStr,
    init: mpv_render_param,
    extra: Option<mpv_render_param>,
) -> Result<*mut mpv_render_context, String> {
    let mut params = vec![
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_API_TYPE,
            api.as_ptr() as *mut c_void,
        ),
        init,
    ];
    params.extend(extra);
    // Screenshots on the GPU (tone-mapped like the screen) and direct rendering need
    // advanced control. Its promise: the render thread never waits on the mpv core.
    let mut advanced: c_int = 1;
    params.push(param(
        mpv_render_param_type_MPV_RENDER_PARAM_ADVANCED_CONTROL,
        &mut advanced as *mut _ as *mut c_void,
    ));
    params.push(param(
        mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
        std::ptr::null_mut(),
    ));
    let mut ctx = std::ptr::null_mut();
    unsafe {
        check(
            mpv_render_context_create(&mut ctx, mpv.0, params.as_mut_ptr()),
            "render context",
        )?
    };
    Ok(ctx)
}

fn param(type_: mpv_render_param_type, data: *mut c_void) -> mpv_render_param {
    mpv_render_param { type_, data }
}

/// Renders into an OpenGL framebuffer `fbo` of size `w`×`h`; `flip_y` for the default
/// framebuffer (fbo 0), whose origin is bottom-left. Returns false if no frame was drawn.
#[cfg(not(target_os = "windows"))]
pub(crate) fn render_gl(
    ctx: *mut mpv_render_context,
    fbo: c_int,
    w: i32,
    h: i32,
    flip_y: bool,
) -> bool {
    let mut target = mpv_opengl_fbo {
        fbo,
        w,
        h,
        internal_format: 0,
    };
    let mut flip: c_int = flip_y.into();
    let mut params = [
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_OPENGL_FBO,
            &mut target as *mut _ as *mut c_void,
        ),
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_FLIP_Y,
            &mut flip as *mut _ as *mut c_void,
        ),
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
            std::ptr::null_mut(),
        ),
    ];
    unsafe { mpv_render_context_render(ctx, params.as_mut_ptr()) >= 0 }
}

/// Renders into `texture`, an `ID3D11Texture2D` of the context's device with
/// render-target binding; mpv keeps no reference to it. Returns false if no frame was drawn.
#[cfg(target_os = "windows")]
pub(crate) fn render_d3d11(ctx: *mut mpv_render_context, texture: *mut c_void) -> bool {
    let mut target = D3d11Fbo { tex: texture };
    let mut params = [
        param(
            MPV_RENDER_PARAM_D3D11_FBO,
            &mut target as *mut _ as *mut c_void,
        ),
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
            std::ptr::null_mut(),
        ),
    ];
    unsafe { mpv_render_context_render(ctx, params.as_mut_ptr()) >= 0 }
}

pub(crate) fn skip_frame(ctx: *mut mpv_render_context) {
    let mut skip: c_int = 1;
    let mut params = [
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_SKIP_RENDERING,
            &mut skip as *mut _ as *mut c_void,
        ),
        param(
            mpv_render_param_type_MPV_RENDER_PARAM_INVALID,
            std::ptr::null_mut(),
        ),
    ];
    unsafe { mpv_render_context_render(ctx, params.as_mut_ptr()) };
}

/// A bare mpv on `url` for tests that drive a platform renderer: no config, no window,
/// paused on the first frame. The caller owns the render context and ends the handle
/// with `mpv_terminate_destroy`.
#[cfg(all(test, target_os = "macos"))]
pub(crate) mod bare {
    use super::*;

    pub(crate) fn create() -> Handle {
        let handle = Handle(unsafe { mpv_create() });
        for (name, value) in [("vo", "libmpv"), ("hwdec", "no"), ("ao", "null")] {
            handle.set_property(name, value).unwrap();
        }
        unsafe { check(mpv_initialize(handle.0), "mpv_initialize") }.unwrap();
        handle.set_property("pause", "yes").unwrap();
        handle
    }

    pub(crate) fn load(handle: Handle, url: &str) {
        handle.command(&["loadfile", url]).unwrap();
    }

    pub(crate) fn get(handle: Handle, name: &str) -> String {
        get_string(handle, name).unwrap_or_default()
    }

    pub(crate) fn destroy(handle: Handle) {
        unsafe { mpv_terminate_destroy(handle.0) };
    }

    pub(crate) fn set_hdr_options(handle: Handle, peak: f64) {
        for (name, value) in edr_options(peak) {
            handle.set_property(name, &value).unwrap();
        }
    }

    pub(crate) const HDR_OPTION_NAMES: [&str; 4] =
        ["target-trc", "target-prim", "target-peak", "dither-depth"];

    pub(crate) fn set(handle: Handle, name: &str, value: &str) {
        handle.set_property(name, value).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_this_libmpv_lacks_is_left_out_and_a_bad_value_is_not() {
        let handle = Handle(unsafe { mpv_create() });
        let lacking = handle.set_option_if_known("no-such-option", "yes");
        let known = handle.set_option_if_known("sub-scale", "1.5");
        let bad = handle.set_option_if_known("sub-scale", "large");
        unsafe { mpv_terminate_destroy(handle.0) };
        assert_eq!(lacking, Ok(false));
        assert_eq!(known, Ok(true));
        assert!(bad.is_err());
    }

    /// The Player passes the Quality setting as a `profile` option before init (so the
    /// user's mpv.conf, loaded during init, still overrides it).
    #[test]
    fn profile_option_before_init_applies_the_profile() {
        let handle = Handle(unsafe { mpv_create() });
        assert!(!handle.0.is_null());
        for (name, value) in [("config", "no"), ("profile", "fast")] {
            check(handle.set_option(name, value).unwrap(), name).unwrap();
        }
        check(unsafe { mpv_initialize(handle.0) }, "mpv_initialize").unwrap();
        let scale = get_string(handle, "scale");
        unsafe { mpv_terminate_destroy(handle.0) };
        assert_eq!(scale.as_deref(), Some("bilinear"));
    }
}
