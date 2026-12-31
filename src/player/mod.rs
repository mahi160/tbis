//! Video Player. Split by concern: this file is lifecycle (open/load/close/quit) and
//! the `PlayerView` type itself; [`playback`] is the current item's state and its
//! server reports, which [`reports`] sends; [`stalls`] counts for Auto quality; [`controls`] is the actions, overlays and `Render` impl, with the
//! top and bottom bars and their menus in `controls::chrome`;
//! [`clock`] is the small pure time-formatting helpers; [`pip`] is Picture-in-Picture;
//! [`sync`] is the subtitle sync strip; [`tracks`] is track selection and memory.

mod clock;
mod controls;
mod fetched;
mod pip;
mod playback;
mod reports;
mod scrub;
mod stalls;
mod subtitles;
mod sync;
#[cfg(test)]
mod tests;
mod tracks;

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use futures::channel::mpsc;
use gpui_kit::component::slider::{SliderEvent, SliderState};
use gpui_kit::*;

pub use crate::components::subtitle_sync::{
    SubDelayEarlier, SubDelayLater, SubSyncAlign, SubSyncNext, SubSyncPrevious, ToggleSubSync,
};
use crate::components::video::InfoGroup;
use crate::config::{Cap, Config, LanguagePref, TrackPrefs};
use crate::jellyfin::{Api, Item, Picks, PlaybackItem, Report};
use crate::mpv::{BenchAction, Mpv, VideoSize};
use crate::now_playing::{NowPlaying, RemoteCommand};
use crate::platform::cursor::hide as hide_cursor;
use crate::platform::power::Awake;
use crate::platform::video::SUPPORTS_PIP;
use crate::shaders::ShaderProfile;
use playback::{About, LOAD_FAILED, Playback, PlayerError, START_FAILED, STOPPED};
pub use reports::Reporter;

actions!(
    player,
    [
        TogglePause,
        SeekBack,
        SeekForward,
        SeekBackLong,
        SeekForwardLong,
        SeekBackNudge,
        SeekForwardNudge,
        FrameBack,
        FrameForward,
        ToggleFullscreen,
        Escape,
        ToggleMute,
        PlayNext,
        VolumeUp,
        VolumeDown,
        CycleAudio,
        CycleSubtitle,
        ToggleSubtitle,
        SpeedUp,
        SpeedDown,
        SpeedReset,
        ChapterPrev,
        ChapterNext,
        SubDelayLaterLong,
        SubDelayEarlierLong,
        AudioDelayLater,
        AudioDelayEarlier,
        SkipSegment,
        PreviousEpisode,
        NextEpisode,
        TogglePlaybackInfo,
        Screenshot,
        CycleShaders,
        TogglePip,
        RevealControls
    ]
);

const CONTEXT: &str = "Player";
const VOLUME_STEP: f64 = 5.;
const AUDIO_DELAY_STEP: f64 = 0.1;
const SUB_DELAY_STEP: f64 = 0.1;
const SUB_DELAY_STEP_LONG: f64 = 1.;

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("space", TogglePause, Some(CONTEXT)),
        KeyBinding::new("left", SeekBack, Some(CONTEXT)),
        KeyBinding::new("right", SeekForward, Some(CONTEXT)),
        // not ctrl: macOS switches Spaces on ctrl-arrows
        KeyBinding::new("alt-left", SeekBackLong, Some(CONTEXT)),
        KeyBinding::new("alt-right", SeekForwardLong, Some(CONTEXT)),
        KeyBinding::new("h", SeekBackNudge, Some(CONTEXT)),
        KeyBinding::new("l", SeekForwardNudge, Some(CONTEXT)),
        KeyBinding::new(",", FrameBack, Some(CONTEXT)),
        KeyBinding::new(".", FrameForward, Some(CONTEXT)),
        KeyBinding::new("f", ToggleFullscreen, Some(CONTEXT)),
        KeyBinding::new("escape", Escape, Some(CONTEXT)),
        KeyBinding::new("m", ToggleMute, Some(CONTEXT)),
        KeyBinding::new("enter", PlayNext, Some(CONTEXT)),
        KeyBinding::new("up", VolumeUp, Some(CONTEXT)),
        KeyBinding::new("down", VolumeDown, Some(CONTEXT)),
        KeyBinding::new("a", CycleAudio, Some(CONTEXT)),
        KeyBinding::new("c", CycleSubtitle, Some(CONTEXT)),
        KeyBinding::new("v", ToggleSubtitle, Some(CONTEXT)),
        KeyBinding::new("backspace", SpeedReset, Some(CONTEXT)),
        KeyBinding::new("shift-.", SpeedUp, Some(CONTEXT)), // '>'
        KeyBinding::new("shift-,", SpeedDown, Some(CONTEXT)), // '<'
        KeyBinding::new("shift-left", ChapterPrev, Some(CONTEXT)),
        KeyBinding::new("shift-right", ChapterNext, Some(CONTEXT)),
        KeyBinding::new("]", SubDelayLater, Some(CONTEXT)),
        KeyBinding::new("[", SubDelayEarlier, Some(CONTEXT)),
        KeyBinding::new("alt-]", SubDelayLaterLong, Some(CONTEXT)),
        KeyBinding::new("alt-[", SubDelayEarlierLong, Some(CONTEXT)),
        KeyBinding::new("t", ToggleSubSync, Some(CONTEXT)),
        KeyBinding::new("shift-]", AudioDelayLater, Some(CONTEXT)),
        KeyBinding::new("shift-[", AudioDelayEarlier, Some(CONTEXT)),
        KeyBinding::new("s", SkipSegment, Some(CONTEXT)),
        KeyBinding::new("shift-p", PreviousEpisode, Some(CONTEXT)),
        KeyBinding::new("shift-n", NextEpisode, Some(CONTEXT)),
        KeyBinding::new("i", TogglePlaybackInfo, Some(CONTEXT)),
        KeyBinding::new("shift-s", Screenshot, Some(CONTEXT)),
        KeyBinding::new("u", CycleShaders, Some(CONTEXT)),
        // bound last: at the same depth, later bindings win over the Player's own
        KeyBinding::new("enter", SubSyncAlign, Some("Player && SubSync")),
        KeyBinding::new("escape", ToggleSubSync, Some("Player && SubSync")),
        KeyBinding::new("shift-,", SubSyncPrevious, Some("Player && SubSync")),
        KeyBinding::new("shift-.", SubSyncNext, Some("Player && SubSync")),
        // ahead of the app's Tab: hidden controls have to come up to be tabbed into
        KeyBinding::new("tab", RevealControls, Some(CONTEXT)),
        KeyBinding::new("shift-tab", RevealControls, Some(CONTEXT)),
    ]);
    if SUPPORTS_PIP {
        cx.bind_keys([KeyBinding::new("p", TogglePip, Some(CONTEXT))]);
    }
}

/// Player left; carries volume and track memory so the app can remember them.
pub struct Closed {
    pub volume: f64,
    pub muted: bool,
    pub track_prefs: TrackPrefs,
}

const HIDE_CONTROLS_AFTER: Duration = Duration::from_secs(3);
const VOLUME_HUD_AFTER: Duration = Duration::from_millis(1200);
const PROGRESS_EVERY: Duration = Duration::from_secs(10);
const CLOCK_EVERY: Duration = Duration::from_secs(30);
/// How often the output is matched to the file and the display.
const DISPLAY_EVERY: Duration = Duration::from_millis(250);
/// How long a resume waits for the last close of the same item to reach the server.
const RESUME_WAIT: Duration = Duration::from_secs(3);

pub struct PlayerView {
    api: Api,
    mpv: Option<Mpv>,
    playback: Playback,
    /// Picture-in-Picture window currently showing this Player's video.
    pip: Option<AnyWindowHandle>,
    /// The PiP window is asked for and not yet open.
    pip_opening: bool,
    /// Window the Player lives in; PiP hands the video back to it.
    main_window: AnyWindowHandle,
    paused: bool,
    /// mpv not advancing; with `!paused`, means buffering.
    core_idle: bool,
    speed: f64,
    audio_delay: f64,
    volume: f64,
    muted: bool,
    seek: Entity<SliderState>,
    volume_slider: Entity<SliderState>,
    focus: FocusHandle,
    controls_visible: bool,
    /// Volume slider forced open by VolumeUp/VolumeDown, independent of mute-button hover.
    volume_hud: bool,
    /// Trackpad scroll not yet turned into a volume step, in px.
    wheel: f32,
    /// Short banner after a key (seek, speed, mute, sync); see `flash`.
    hud: Option<SharedString>,
    menu_open: bool,
    track_prefs: TrackPrefs,
    /// Settings' preferred languages (read-only here).
    language: LanguagePref,
    /// Settings' streaming cap; over it the server may transcode.
    max_bitrate_mbps: Cap,
    default_bitrate_mbps: Cap,
    /// Upscaling shaders active in mpv.
    shaders: ShaderProfile,
    /// Held while video actually plays; synced in `render`.
    awake: Option<Awake>,
    /// Media keys + Control Center.
    now_playing: Option<NowPlaying>,
    remote: mpsc::UnboundedSender<RemoteCommand>,
    /// Playback Info overlay rows while open; refreshed every second by `_info`.
    info: Option<Vec<InfoGroup>>,
    _info: Task<()>,
    _hide: Task<()>,
    _volume_hud: Task<()>,
    _hud: Task<()>,
    _tasks: Vec<Task<()>>,
    _subscriptions: [Subscription; 3],
}

impl EventEmitter<Closed> for PlayerView {}

impl PlayerView {
    pub fn new(
        api: Api,
        reports: Reporter,
        item: &Item,
        config: &Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let pressed = std::time::Instant::now();
        let (volume, muted) = (config.volume, config.muted);
        let seek = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.0001));
        let volume_slider = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(volume as f32)
        });
        let this = cx.entity();
        let _subscriptions = [
            cx.observe_in(&this, window, |this, _, window, cx| {
                this.sync_surroundings(window, cx)
            }),
            cx.subscribe_in(&seek, window, |this, _, event, window, cx| {
                this.on_seek(event, window, cx)
            }),
            cx.subscribe_in(&volume_slider, window, |this, _, event, window, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                this.with_mpv("set_volume", |mpv| mpv.set_volume(value.end() as f64));
                this.show_controls(window, cx);
            }),
        ];

        let mut playback = Playback::new(About::new(item, &api), reports.sender(), cx);

        let (events_tx, mut events_rx) = mpsc::unbounded();
        let defaults: Vec<(&str, String)> = config
            .settings
            .subtitles
            .mpv_options()
            .into_iter()
            .chain(config.settings.audio.mpv_options())
            // smooth motion; mpv keeps audio timing until it knows the refresh rate
            // (`follow_display`), and with audio passthrough
            .chain([("video-sync", "display-resample".to_string())])
            // as an option, not `apply-profile`, so the user's mpv.conf still overrides it
            .chain(
                config
                    .settings
                    .video_quality
                    .mpv_profile()
                    .map(|profile| ("profile", profile.to_string())),
            )
            .collect();
        let (mpv, mpv_error) = match Mpv::new(window, &api.auth_header(), &defaults, events_tx) {
            Ok(mpv) => {
                mpv.bench_action(BenchAction::Play, pressed);
                logged("set_volume", mpv.set_volume(volume));
                logged("set_mute", mpv.set_mute(muted));
                (Some(mpv), None)
            }
            Err(err) => {
                let message = format!("Cannot start player: {err}");
                crate::log::write(&format!("player error: {message}"));
                (
                    None,
                    Some(PlayerError {
                        title: START_FAILED,
                        detail: message.into(),
                    }),
                )
            }
        };
        playback.error = mpv_error;

        let mut tasks = Vec::new();
        tasks.push(cx.spawn_in(window, async move |this, cx| {
            while let Some(event) = events_rx.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.on_mpv(event, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));
        if mpv.is_some() {
            tasks.push(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(PROGRESS_EVERY).await;
                    let Ok(()) = this.update(cx, |this, _| {
                        if !this.paused {
                            this.report(Report::Progress);
                        }
                    }) else {
                        break;
                    };
                }
            }));
        }

        if mpv.is_some() {
            tasks.push(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(DISPLAY_EVERY).await;
                    let Ok(()) = this.update(cx, |this, cx| {
                        if this.mpv.as_mut().is_some_and(|mpv| mpv.follow_display()) {
                            this.playback.info_static = None;
                            cx.notify();
                        }
                    }) else {
                        break;
                    };
                }
            }));
        }

        // clock and "ends at" stay current while paused
        tasks.push(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(CLOCK_EVERY).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    break;
                }
            }
        }));

        let (remote, mut remote_rx) = mpsc::unbounded();
        tasks.push(cx.spawn_in(window, async move |this, cx| {
            while let Some(command) = remote_rx.next().await {
                if this
                    .update_in(cx, |this, window, cx| this.on_remote(command, window, cx))
                    .is_err()
                {
                    break;
                }
            }
        }));

        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut this = Self {
            api,
            mpv,
            playback,
            pip: None,
            pip_opening: false,
            main_window: window.window_handle(),
            paused: false,
            core_idle: true,
            speed: 1.,
            audio_delay: 0.,
            volume,
            muted,
            seek,
            volume_slider,
            focus,
            controls_visible: true,
            volume_hud: false,
            wheel: 0.,
            hud: None,
            menu_open: false,
            track_prefs: config.track_prefs(),
            language: config.settings.language.clone(),
            max_bitrate_mbps: config.settings.max_bitrate_mbps,
            default_bitrate_mbps: config.settings.max_bitrate_mbps,
            shaders: ShaderProfile::Off,
            awake: None,
            now_playing: None,
            remote,
            info: None,
            _info: Task::ready(()),
            _hide: Task::ready(()),
            _volume_hud: Task::ready(()),
            _hud: Task::ready(()),
            _tasks: tasks,
            _subscriptions,
        };
        if config.settings.shaders != ShaderProfile::Off {
            this.apply_shaders(config.settings.shaders, false, window, cx);
        }
        this.restore_item_preferences();
        this.load(item.id.clone(), None, cx);
        this.show_controls(window, cx);
        this
    }

    /// Fetches fresh play details, starts playback at `start_at` (else the server's
    /// resume point), then looks up segments and neighbouring Episodes together,
    /// and the Now Playing artwork last.
    fn load(&mut self, item_id: String, start_at: Option<f64>, cx: &mut Context<Self>) {
        if self.mpv.is_none() {
            return;
        }
        self.playback.start_at = start_at;
        let api = self.api.clone();
        let artwork_url = self.playback.about.artwork_url.clone();
        let cap = self.max_bitrate_mbps;
        let (prefs, preferred) = (self.track_prefs.clone(), self.language.clone());
        // only a resume asks the server where to start, which it learns from the last
        // close's report; a bounded wait, as a stuck server must not stop playback
        let stopped = start_at
            .is_none()
            .then(|| reports::after_stop(&self.playback.reports, &item_id));
        self.playback._load = cx.spawn(async move |this, cx| {
            if let Some(stopped) = stopped {
                let deadline = cx.background_executor().timer(RESUME_WAIT);
                futures::future::select(std::pin::pin!(stopped), deadline).await;
            }
            let picks = |item: &PlaybackItem| Picks {
                audio: tracks::converted_audio(item, &prefs, &preferred),
                subtitle: subtitles::burn_in(item, &prefs, &preferred),
            };
            let result = api.playback_item(&item_id, cap, picks).await;
            let Ok(item) = &result else {
                this.update(cx, |this, cx| this.start(result, start_at, cx))
                    .ok();
                return;
            };
            let series_id = item.series_id.clone();
            let Ok(()) = this.update(cx, |this, cx| this.start(result, start_at, cx)) else {
                return;
            };
            Self::look_up_extras(this, api, item_id, series_id, artwork_url, cx).await;
        });
    }

    /// Segments, neighbouring Episodes and Now Playing artwork, each applied as it
    /// answers: a slow one holds back neither Skip nor Autoplay.
    async fn look_up_extras(
        this: WeakEntity<Self>,
        api: Api,
        item_id: String,
        series_id: Option<String>,
        artwork_url: Option<String>,
        cx: &AsyncApp,
    ) {
        let segments = async {
            let result = api.segments(&item_id).await;
            this.update(&mut cx.clone(), |this, cx| match result {
                Ok(segments) => {
                    this.playback.about.segments = segments;
                    cx.notify();
                }
                // pre-10.10 servers 404 here: just no skip button
                Err(err) => crate::log::write(&format!("media segments lookup failed: {err}")),
            })
            .ok();
        };
        let episodes = async {
            let Some(series_id) = &series_id else {
                return;
            };
            let result = api.adjacent_episodes(series_id, &item_id).await;
            this.update(&mut cx.clone(), |this, cx| match result {
                Ok((previous, next)) => {
                    this.playback.about.previous = previous;
                    this.playback.about.next = next;
                    cx.notify();
                }
                Err(err) => crate::log::write(&format!("next episode lookup failed: {err}")),
            })
            .ok();
        };
        let artwork = async {
            let Some(url) = &artwork_url else {
                return;
            };
            match api.bytes(url).await {
                Ok(bytes) => {
                    this.update(&mut cx.clone(), |this, _| {
                        if let Some(now_playing) = &this.now_playing {
                            now_playing.set_artwork(&bytes);
                        }
                        this.playback.about.artwork = Some(bytes);
                    })
                    .ok();
                }
                Err(err) => crate::log::write(&format!("artwork fetch failed: {err}")),
            }
        };
        futures::join!(segments, episodes, artwork);
    }

    fn start(
        &mut self,
        result: anyhow::Result<PlaybackItem>,
        start_at: Option<f64>,
        cx: &mut Context<Self>,
    ) {
        match result {
            Ok(item) => {
                let start = start_at.unwrap_or_else(|| item.resume_seconds());
                self.playback.time = start;
                self.playback.item = Some(Arc::new(item));
                self.open(start);
            }
            Err(err) => self.fail(LOAD_FAILED, format!("Cannot load item: {err}")),
        }
        cx.notify();
    }

    /// Points mpv at the current item's stream from `at`; the new load, or `None` after
    /// failing (the stream then torn down).
    fn open(&mut self, at: f64) -> Option<i64> {
        let (Some(mpv), Some(item)) = (&self.mpv, &self.playback.item) else {
            return None;
        };
        mpv.bench_route(item.stream.route.label());
        match mpv.load(&item.stream.url, at) {
            Ok(load) => {
                self.playback.load = Some(load);
                Some(load)
            }
            Err(err) => {
                logged("stop", mpv.stop());
                self.queue_teardown(reports::Teardown::unopened(item.clone()));
                self.fail(STOPPED, err);
                None
            }
        }
    }

    /// Ends the current load for quit, with a shorter wait for mpv than a close. The
    /// app then waits for the report queue.
    pub fn end_for_quit(&mut self) {
        self.playback._load = Task::ready(());
        remove_fetched_copies();
        if let Some(teardown) = self.release_stream() {
            self.queue_teardown_for_quit(teardown);
        }
    }

    /// What to remember: carried by `Closed` on a normal close, read on quit.
    pub fn remembered(&self) -> Closed {
        Closed {
            volume: self.volume,
            muted: self.muted,
            track_prefs: self.track_prefs.clone(),
        }
    }

    /// Runs an mpv call, logging its failure as `what`; nothing without mpv.
    fn with_mpv<T, E: std::fmt::Display>(
        &self,
        what: &str,
        call: impl FnOnce(&Mpv) -> Result<T, E>,
    ) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged(what, call(mpv));
        }
    }
}

/// Logs a failed mpv call the Player can carry on without.
pub(super) fn logged<T, E: std::fmt::Display>(what: &str, result: Result<T, E>) {
    if let Err(err) = result {
        crate::log::write(&format!("mpv: {what} failed: {err}"));
    }
}

/// Removes the subtitle copies Players fetched. Also run at startup, for any a crash
/// (or, on Windows, mpv still holding one at quit) left behind.
pub fn remove_fetched_copies() {
    fetched::remove_copies(&crate::support_dir::app_support_dir());
}

/// Sizes mpv's video to `window`'s viewport in device pixels.
fn fit_video(video: &VideoSize, window: &Window) {
    let size = window.viewport_size();
    let scale = window.scale_factor();
    video.set(
        (size.width.as_f32() * scale).round() as i32,
        (size.height.as_f32() * scale).round() as i32,
        scale,
    );
}

impl PlayerView {
    /// Ends the load and closes PiP, whose window would outlive the Player. The caller
    /// then drops the Player.
    pub fn tear_down(&mut self, cx: &mut App) {
        self.playback._load = Task::ready(());
        remove_fetched_copies();
        self.end_current();
        self.drop_pip(cx);
    }

    /// Reports stop and asks the app to leave the Player. Tears down mpv on drop.
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.tear_down(cx);
        cx.emit(self.remembered());
    }
}
