//! Player actions, overlays (error, PiP notice, info, up-next, skip), and the `Render`
//! impl; the top and bottom bars live in [`chrome`].

use gpui_kit::component::notification::Notification;
use gpui_kit::component::slider::SliderEvent;
use gpui_kit::component::{Icon, WindowExt as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::button::{VegaSize as _, button, round_icon};
use crate::components::subtitle_sync::SYNC_CONTEXT;
use crate::components::video::{
    bottom_bar, info_panel, overlay_announcement, overlay_corner, overlay_spinner, pip_notice,
    playback_error, up_next_card, video_surface,
};
use crate::config::SeekSteps;
use crate::design::overlay;
use crate::jellyfin::SegmentKind;
use crate::mpv::TrackKind;
use crate::now_playing::{Info, NowPlaying, RemoteCommand};
use crate::shaders::ShaderProfile;

use super::clock::format_time;
use super::logged;
mod chrome;

use super::{
    AUDIO_DELAY_STEP, AudioDelayEarlier, AudioDelayLater, CONTEXT, ChapterNext, ChapterPrev,
    CycleAudio, CycleShaders, CycleSubtitle, Escape, FrameBack, FrameForward, HIDE_CONTROLS_AFTER,
    NextEpisode, PlayNext, PlayerView, PreviousEpisode, RevealControls, SUB_DELAY_STEP,
    SUB_DELAY_STEP_LONG, Screenshot, SeekBack, SeekBackLong, SeekBackNudge, SeekForward,
    SeekForwardLong, SeekForwardNudge, SkipSegment, SpeedDown, SpeedReset, SpeedUp,
    SubDelayEarlier, SubDelayEarlierLong, SubDelayLater, SubDelayLaterLong, ToggleFullscreen,
    ToggleMute, TogglePause, TogglePip, TogglePlaybackInfo, ToggleSubtitle, VOLUME_STEP,
    VolumeDown, VolumeUp, hide_cursor,
};
use crate::platform::video::SUPPORTS_PIP;

const INFO_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Playback info values fixed for a file and its selected tracks; `None` until mpv knows.
#[derive(Clone)]
pub(super) struct StaticInfo {
    method: Option<String>,
    container: Option<String>,
    video_codec: Option<String>,
    resolution: Option<String>,
    fps: Option<String>,
    colour: Option<String>,
    hwdec: Option<String>,
    audio_codec: Option<String>,
    channels: Option<String>,
}

impl StaticInfo {
    /// Every value known; until then each tick reads them again.
    fn complete(&self) -> bool {
        [
            &self.method,
            &self.container,
            &self.video_codec,
            &self.resolution,
            &self.fps,
            &self.colour,
            &self.hwdec,
            &self.audio_codec,
            &self.channels,
        ]
        .iter()
        .all(|v| v.is_some())
    }
}
const SPEEDS: [f64; 7] = [0.5, 0.75, 1., 1.25, 1.5, 1.75, 2.];

const WHEEL_PX_PER_STEP: f32 = 40.;

/// Accumulates trackpad travel; a reversal starts a fresh volume step.
fn wheel_step(carry: &mut f32, dy: f32) -> i32 {
    if dy * *carry < 0. {
        *carry = 0.;
    }
    *carry += dy;
    if carry.abs() < WHEEL_PX_PER_STEP {
        return 0;
    }
    let direction = if *carry > 0. { 1 } else { -1 };
    *carry = 0.;
    direction
}

impl PlayerView {
    pub(super) fn sync_seek_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.playback.scrubbing.is_none() && self.playback.duration > 0. {
            let fraction = (self.playback.time / self.playback.duration) as f32;
            self.seek
                .update(cx, |s, cx| s.set_value(fraction, window, cx));
        }
    }

    pub(super) fn on_seek(
        &mut self,
        event: &SliderEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SliderEvent::Change(value) => {
                self.playback.scrubbing = Some(value.end() as f64 * self.playback.duration)
            }
            SliderEvent::Release(value) => {
                self.playback.scrubbing = None;
                if let Some(mpv) = &self.mpv {
                    logged(
                        "seek",
                        mpv.seek(value.end() as f64 * self.playback.duration),
                    );
                }
            }
        }
        self.show_controls(window, cx);
    }

    /// Controls keep focus on the Player so Space etc. never re-trigger a clicked button.
    pub(crate) fn refocus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus.focus(window, cx);
        self.show_controls(window, cx);
    }

    /// Whether a Space or Enter shortcut is the Player's. A control the keyboard is on
    /// keeps the key for itself; clicks never leave focus on one (sliders: `keeping_focus`).
    fn surface_key(&self, window: &Window, cx: &mut Context<Self>) -> bool {
        let on_surface = self.focus.is_focused(window);
        if !on_surface {
            cx.propagate();
        }
        on_surface
    }

    fn pause_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("set_pause", mpv.set_pause(!self.paused));
        }
        self.refocus(window, cx);
    }

    /// Relative seek by the configured step; `long` picks the Option+arrow one.
    fn seek_step(
        &mut self,
        forward: bool,
        long: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.seek_by_step(forward, long, cx);
        let steps = *cx.global::<SeekSteps>();
        let seconds = if long { steps.long } else { steps.short };
        let sign = if forward { "+" } else { "\u{2212}" };
        self.flash(format!("{sign}{seconds} s"), window, cx);
        self.show_controls(window, cx);
    }

    /// `seek_step` without the Player window, for PiP's keys.
    pub(super) fn seek_by_step(&self, forward: bool, long: bool, cx: &App) {
        let steps = cx.global::<SeekSteps>();
        let seconds = f64::from(if long { steps.long } else { steps.short });
        if let Some(mpv) = self.mpv.as_ref() {
            logged(
                "seek_by",
                mpv.seek_by(if forward { seconds } else { -seconds }),
            );
        }
    }

    fn seek_back_nudge(&mut self, _: &SeekBackNudge, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("seek_by", mpv.seek_by(-5.));
        }
        self.show_controls(window, cx);
    }

    fn seek_forward_nudge(
        &mut self,
        _: &SeekForwardNudge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("seek_by", mpv.seek_by(5.));
        }
        self.show_controls(window, cx);
    }

    fn frame_back(&mut self, _: &FrameBack, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("frame_step", mpv.frame_step(false));
        }
        self.show_controls(window, cx);
    }

    fn frame_forward(&mut self, _: &FrameForward, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("frame_step", mpv.frame_step(true));
        }
        self.show_controls(window, cx);
    }

    fn toggle_mute(&mut self, _: &ToggleMute, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            logged("set_mute", mpv.set_mute(!self.muted));
        }
        let message = if self.muted { "Unmuted" } else { "Muted" };
        self.flash(message.into(), window, cx);
        self.refocus(window, cx);
    }

    /// Actual volume updates come back through `PlayerEvent::Volume`, as with slider drags.
    fn nudge_volume(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(mpv) = self.mpv.as_ref() {
            let volume = if up {
                (self.volume + VOLUME_STEP).min(100.)
            } else {
                (self.volume - VOLUME_STEP).max(0.)
            };
            logged("set_volume", mpv.set_volume(volume));
        }
        self.show_controls(window, cx);
        self.show_volume_hud(window, cx);
    }

    fn cycle_audio(&mut self, _: &CycleAudio, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_track(TrackKind::Audio, cx);
        self.refocus(window, cx);
    }

    fn cycle_subtitle(&mut self, _: &CycleSubtitle, window: &mut Window, cx: &mut Context<Self>) {
        self.cycle_track(TrackKind::Subtitle, cx);
        self.refocus(window, cx);
    }

    fn toggle_subtitle_action(
        &mut self,
        _: &ToggleSubtitle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_subtitle(cx);
        self.refocus(window, cx);
    }

    fn chapter_prev(&mut self, _: &ChapterPrev, window: &mut Window, cx: &mut Context<Self>) {
        self.seek_chapter(-1);
        self.show_controls(window, cx);
    }

    fn chapter_next(&mut self, _: &ChapterNext, window: &mut Window, cx: &mut Context<Self>) {
        self.seek_chapter(1);
        self.show_controls(window, cx);
    }

    fn adjust_sub_delay(&mut self, delta: f64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(delay) = self.sub_delay() else {
            crate::log::write("failed to read sub-delay");
            return;
        };
        self.set_sub_delay(delay + delta, window, cx);
    }

    pub(super) fn sub_delay(&self) -> Option<f64> {
        self.mpv.as_ref()?.property("sub-delay")?.parse().ok()
    }

    /// Writes and remembers the subtitle delay for this item.
    pub(super) fn set_sub_delay(
        &mut self,
        delay: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(mpv) = self.mpv.as_ref() else {
            return false;
        };
        let delay = (delay * 1000.).round() / 1000.;
        if let Err(err) = mpv.set_property("sub-delay", &delay.to_string()) {
            crate::log::write(&format!("failed to set sub-delay: {err}"));
            return false;
        }
        self.track_prefs
            .playback
            .entry(self.playback.source.id.clone())
            .or_default()
            .subtitle_delay = Some(delay);
        if self.playback.sync.is_none() {
            self.flash(format!("Subtitle sync: {delay:+.1} s"), window, cx);
        }
        self.show_controls(window, cx);
        true
    }

    fn adjust_audio_delay(&mut self, delta: f64, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mpv) = self.mpv.as_ref() else {
            return;
        };
        if let Err(err) = mpv.adjust_audio_delay(delta) {
            crate::log::write(&format!("failed to adjust audio delay: {err}"));
            return;
        }
        let Some(delay) = mpv
            .property("audio-delay")
            .and_then(|value| value.parse::<f64>().ok())
        else {
            crate::log::write("failed to read audio-delay");
            return;
        };
        self.audio_delay = delay;
        self.flash(format!("Audio sync: {delay:+.1} s"), window, cx);
        self.show_controls(window, cx);
    }

    /// Shows `message` in the banner for a moment; a newer message replaces it.
    fn flash(&mut self, message: String, window: &mut Window, cx: &mut Context<Self>) {
        self.hud = Some(message.into());
        self._hud = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(super::VOLUME_HUD_AFTER)
                .await;
            this.update(cx, |this, cx| {
                this.hud = None;
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn speed_reset(&mut self, _: &SpeedReset, window: &mut Window, cx: &mut Context<Self>) {
        self.set_speed(1.);
        self.flash(format!("{}\u{d7}", self.speed), window, cx);
        self.show_controls(window, cx);
    }

    /// `SPEEDS[2]` is `1.` -- the fallback if `self.speed` somehow isn't in the list.
    fn step_speed(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>) {
        let current = SPEEDS.iter().position(|&s| s == self.speed).unwrap_or(2);
        let next = (current as i32 + direction).clamp(0, SPEEDS.len() as i32 - 1) as usize;
        self.set_speed(SPEEDS[next]);
        self.flash(format!("{}\u{d7}", self.speed), window, cx);
        self.show_controls(window, cx);
    }

    fn fullscreen_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        window.toggle_fullscreen();
        self.refocus(window, cx);
    }

    /// Leaves a focused control first; then cancels Autoplay while its card shows, else
    /// leaves fullscreen.
    fn escape(&mut self, _: &Escape, window: &mut Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            self.refocus(window, cx);
            return;
        }
        if self.up_next().is_some() {
            self.playback.next_cancelled = true;
        } else if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.show_controls(window, cx);
    }

    #[cfg(target_os = "linux")]
    pub(super) fn on_remote(
        &mut self,
        command: RemoteCommand,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        match command {}
    }

    #[cfg(not(target_os = "linux"))]
    pub(super) fn on_remote(
        &mut self,
        command: RemoteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            RemoteCommand::Play | RemoteCommand::Pause => {
                if let Some(mpv) = self.mpv.as_ref() {
                    logged(
                        "set_pause",
                        mpv.set_pause(matches!(command, RemoteCommand::Pause)),
                    );
                }
            }
            RemoteCommand::Toggle => self.pause_toggle(window, cx),
            RemoteCommand::SkipForward => self.seek_step(true, false, window, cx),
            RemoteCommand::SkipBackward => self.seek_step(false, false, window, cx),
            RemoteCommand::Seek(seconds) => {
                if let Some(mpv) = self.mpv.as_ref() {
                    logged("seek", mpv.seek(seconds));
                }
            }
            RemoteCommand::Previous => self.previous_episode(&PreviousEpisode, window, cx),
            RemoteCommand::Next => self.next_episode(&NextEpisode, window, cx),
        }
    }

    /// Creates, updates and drops Now Playing to match the Player; called on every
    /// notification and time update.
    pub(super) fn sync_now_playing(&mut self, window: &Window, cx: &App) {
        let wanted = self.playback.item.is_some() && self.playback.error.is_none();
        if !wanted {
            self.now_playing = None;
        } else if self.now_playing.is_none() {
            let step = f64::from(cx.global::<SeekSteps>().short);
            let now_playing = NowPlaying::new(window, self.remote.clone(), step);
            if let Some(bytes) = &self.playback.artwork {
                now_playing.set_artwork(bytes);
            }
            self.now_playing = Some(now_playing);
        }
        let Some(now_playing) = &mut self.now_playing else {
            return;
        };
        now_playing.set_episode_nav(
            self.playback.previous.is_some(),
            self.playback.next.is_some(),
        );
        // Episode: "S01E06 · Name" over the Series title; Movie: its name alone
        let (title, subtitle) = match &self.playback.subtitle {
            Some(episode) => (episode.to_string(), Some(self.playback.title.to_string())),
            None => (self.playback.title.to_string(), None),
        };
        now_playing.update(&Info {
            title,
            subtitle,
            duration: self.playback.duration,
            elapsed: self.playback.time,
            rate: if self.paused { 0. } else { self.speed },
        });
    }

    /// Switches to the Episode before this one; this one is reported, not marked played.
    pub(super) fn previous_episode(
        &mut self,
        _: &PreviousEpisode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(previous) = self.playback.previous.clone() {
            self.play_next(previous, window, cx);
        }
    }

    /// Like the skip button: switches without counting this Episode watched.
    pub(super) fn next_episode(
        &mut self,
        _: &NextEpisode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(next) = self.playback.next.clone() {
            self.play_next(next, window, cx);
        }
    }

    fn cycle_shaders(&mut self, _: &CycleShaders, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_shaders(self.shaders.next(), true, window, cx);
    }

    /// Switches the in-window mpv to `profile`; on failure falls back to no shaders
    /// with an error toast, playback unaffected. `announce` toasts the new profile.
    pub(super) fn apply_shaders(
        &mut self,
        profile: ShaderProfile,
        announce: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mpv) = &self.mpv else {
            return;
        };
        let result = profile
            .mpv_value()
            .and_then(|value| mpv.set_property("glsl-shaders", &value));
        let note = match result {
            Ok(()) => {
                self.shaders = profile;
                announce.then(|| Notification::info(format!("Upscaling: {}", profile.label())))
            }
            Err(err) => {
                logged("set_property", mpv.set_property("glsl-shaders", ""));
                self.shaders = ShaderProfile::Off;
                Some(Notification::error(format!("Upscaling unavailable: {err}")))
            }
        };
        if let Some(note) = note {
            window.push_notification(note, cx);
        }
    }

    /// Saves the current frame to `~/Pictures/tbis`, named after the item and position.
    fn screenshot(&mut self, _: &Screenshot, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mpv) = self.mpv.as_ref() else {
            return;
        };
        let name = match &self.playback.subtitle {
            Some(episode) => format!("{} {episode}", self.playback.title),
            None => self.playback.title.to_string(),
        };
        // position as h-mm-ss: `:` and `/` are not filename-safe on macOS
        let at = format_time(self.playback.time).replace(':', "-");
        // Windows disallows these characters; `/` and `:` also break macOS names.
        let file =
            format!("{name} {at}.png").replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
        let dir = dirs::picture_dir().unwrap_or_default().join("tbis");
        let result = std::fs::create_dir_all(&dir)
            .map_err(|err| err.to_string())
            .and_then(|()| mpv.screenshot(&dir.join(&file).to_string_lossy()));
        let note = match result {
            Ok(()) => Notification::success(format!("Screenshot saved to Pictures/tbis/{file}")),
            Err(err) => Notification::error(format!("Screenshot failed: {err}")),
        };
        window.push_notification(note, cx);
    }

    fn toggle_playback_info(
        &mut self,
        _: &TogglePlaybackInfo,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.info.take().is_some() {
            self._info = Task::ready(()); // stops polling
        } else {
            self.info = Some(self.playback_info());
            self._info = cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(INFO_EVERY).await;
                    let Ok(()) = this.update(cx, |this, cx| {
                        this.info = Some(this.playback_info());
                        cx.notify();
                    }) else {
                        break;
                    };
                }
            });
        }
        self.refocus(window, cx);
    }

    /// Stats from mpv, grouped; "—" for whatever it can't report right now. The
    /// file/track values are read until all are known, then reused until the track list
    /// changes; only the live stream stats are read every tick.
    fn playback_info(&mut self) -> Vec<super::InfoGroup> {
        let fixed = match self.playback.info_static.clone() {
            Some(fixed) if fixed.complete() => fixed,
            _ => {
                let fixed = self.static_info();
                self.playback.info_static = Some(fixed.clone());
                fixed
            }
        };
        let mpv = self.mpv.as_ref();
        let get = |name: &str| {
            mpv.and_then(|mpv| mpv.property(name))
                .filter(|v| !v.is_empty())
        };
        let num = |name: &str| get(name).and_then(|v| v.parse::<f64>().ok());
        let or_dash = |v: Option<String>| v.unwrap_or_else(|| "\u{2014}".into());
        let bitrate = match (num("video-bitrate"), num("audio-bitrate")) {
            (None, None) => None,
            (video, audio) => Some(format!(
                "{:.1} Mb/s",
                (video.unwrap_or(0.) + audio.unwrap_or(0.)) / 1e6
            )),
        };
        let dropped = [num("frame-drop-count"), num("decoder-frame-drop-count")]
            .into_iter()
            .flatten()
            .map(|n| n as u64)
            .reduce(|a, b| a + b)
            .map(|n| n.to_string());
        vec![
            (
                "Stream",
                vec![
                    ("Play method", or_dash(fixed.method)),
                    ("Container", or_dash(fixed.container)),
                    ("Bitrate", or_dash(bitrate)),
                    (
                        "Buffered",
                        or_dash(num("demuxer-cache-duration").map(|s| format!("{s:.0} s ahead"))),
                    ),
                    ("Dropped frames", or_dash(dropped)),
                ],
            ),
            (
                "Video",
                vec![
                    ("Codec", or_dash(fixed.video_codec)),
                    ("Resolution", or_dash(fixed.resolution)),
                    ("Frame rate", or_dash(fixed.fps)),
                    ("Colour", or_dash(fixed.colour)),
                    ("Hardware decoding", or_dash(fixed.hwdec)),
                ],
            ),
            (
                "Audio",
                vec![
                    ("Codec", or_dash(fixed.audio_codec)),
                    ("Channels", or_dash(fixed.channels)),
                ],
            ),
        ]
    }

    /// Playback info values that only change with the file or the selected tracks.
    fn static_info(&self) -> StaticInfo {
        let mpv = self.mpv.as_ref();
        let get = |name: &str| {
            mpv.and_then(|mpv| mpv.property(name))
                .filter(|v| !v.is_empty())
        };
        let num = |name: &str| get(name).and_then(|v| v.parse::<f64>().ok());
        let resolution = get("video-params/w")
            .zip(get("video-params/h"))
            .map(|(w, h)| format!("{w}\u{d7}{h}"));
        let fps = num("container-fps").map(|fps| format!("{fps:.3} fps"));
        let gamma = get("video-params/gamma");
        let hdr = gamma.as_deref().and_then(|g| match g {
            "pq" => Some("PQ"),
            "hlg" => Some("HLG"),
            _ => None,
        });
        let colour = match hdr {
            Some(kind) => format!("HDR ({kind}) \u{2192} tone-mapped to SDR"),
            None => [get("video-params/primaries"), gamma]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" / "),
        };
        let method = self
            .playback
            .item
            .as_ref()
            .map(|item| item.stream.route.label().into());
        // "Opus (Opus Interactive Audio Codec)" -> "Opus"
        let codec =
            |name: &str| get(name).map(|c| c.split(" (").next().unwrap_or_default().to_string());
        StaticInfo {
            method,
            container: get("file-format"),
            video_codec: codec("video-codec"),
            resolution,
            fps,
            colour: (!colour.is_empty()).then_some(colour),
            hwdec: get("hwdec-current").map(|h| if h == "no" { "off".into() } else { h }),
            audio_codec: codec("audio-codec"),
            channels: get("audio-params/hr-channels"),
        }
    }

    fn play_next_now(&mut self, _: &PlayNext, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(next) = self.up_next().cloned() {
            self.playback.finished = true; // Play now / Enter counts the current Episode watched
            self.play_next(next, window, cx);
        }
    }

    /// Moves the video into the PiP window; again moves it back.
    fn toggle_pip(&mut self, _: &TogglePip, window: &mut Window, cx: &mut Context<Self>) {
        if self.pip.is_some() {
            self.leave_pip(window, cx);
        } else {
            self.enter_pip(window, cx);
        }
    }

    /// Pops the volume slider open (normally hidden behind a hover on the mute button)
    /// so VolumeUp/VolumeDown give visible feedback, then folds it back after a beat.
    fn show_volume_hud(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.volume_hud = true;
        self._volume_hud = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor()
                .timer(super::VOLUME_HUD_AFTER)
                .await;
            this.update(cx, |this, cx| {
                this.volume_hud = false;
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    pub(super) fn show_controls(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.controls_visible {
            crate::platform::cursor::show();
        }
        self.controls_visible = true;
        self.arm_hide(window, cx);
        cx.notify();
    }

    /// Whether a control-bar menu is open. An open menu holds focus, and one whose
    /// button goes away on an Episode change closes without reporting it, so the flag
    /// alone can be stale.
    fn menu_showing(&self, window: &Window) -> bool {
        self.menu_open && !self.focus.is_focused(window)
    }

    fn arm_hide(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._hide = cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(HIDE_CONTROLS_AFTER).await;
            this.update_in(cx, |this, window, cx| {
                // controls stay under a keyboard user
                let on_control =
                    !this.focus.is_focused(window) && this.focus.contains_focused(window, cx);
                let busy = this.paused
                    || this.menu_showing(window)
                    || on_control
                    || this.playback.scrubbing.is_some();
                if !busy && this.playback.error.is_none() {
                    this.controls_visible = false;
                    // the timeline goes with the controls, and no leave event follows
                    this.playback.hover_time = None;
                    hide_cursor();
                    cx.notify();
                }
            })
            .ok();
        });
    }
}

impl PlayerView {
    /// Matches sleep inhibition, Now Playing and PiP to the Player's state. Run on every
    /// notification, not from `render`: a minimized window is not redrawn, and PiP can
    /// pause or fail meanwhile.
    pub(super) fn sync_surroundings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let playing = self.playback.started && self.playback.error.is_none() && !self.paused;
        if playing != self.awake.is_some() {
            self.awake = playing.then(super::Awake::new);
        }
        self.sync_now_playing(window, cx);
        // PiP shows no errors, so the video returns to the window that does
        if self.playback.error.is_some() && self.pip.is_some() {
            self.leave_pip(window, cx);
        }
    }
}

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // in PiP, its window sizes the video
        if let Some(mpv) = &self.mpv
            && self.pip.is_none()
        {
            super::fit_video(&mpv.video_size(), window);
        }

        let time = self.playback.scrubbing.unwrap_or(self.playback.time);
        // the sync strip outlasts the controls: alone at the bottom once they hide
        let strip = self
            .pip
            .is_none()
            .then(|| self.sync_strip(window, cx))
            .flatten();
        let (chrome, strip) = if self.controls_visible || self.playback.error.is_some() {
            let chrome = (
                self.top_chrome(cx),
                self.bottom_chrome(time, strip, window, cx),
            );
            (Some(chrome), None)
        } else {
            let strip =
                strip.map(|strip| bottom_bar(strip).absolute().left_0().right_0().bottom_0());
            (None, strip)
        };

        let error = self.playback.error.clone().map(|error| {
            // without a renderer there is nothing to reload into
            let retry: Option<OnClick> = self.mpv.is_some().then(|| {
                Box::new(cx.listener(|this, _, _, cx| this.reload_current(cx))) as OnClick
            });
            let back = Box::new(cx.listener(|this, _, window, cx| this.close(window, cx)));
            playback_error(error.title, error.detail, retry, back, cx)
        });

        // the error panel takes this spot
        let in_pip = (self.pip.is_some() && self.playback.error.is_none()).then(|| {
            let back = button("pip-notice-return", "Return to Player")
                .tooltip_with_action("Return to Player", &TogglePip, Some(CONTEXT))
                .on_click(cx.listener(|this, _, window, cx| this.leave_pip(window, cx)));
            pip_notice(back)
        });
        let buffering =
            (self.core_idle && !self.paused && self.pip.is_none() && self.playback.error.is_none())
                .then(overlay_spinner);
        // up-next card's Play now already covers skipping credits
        let skip = self
            .active_segment()
            .filter(|s| !(s.kind == SegmentKind::Outro && self.up_next().is_some()))
            .map(|segment| {
                let label = match segment.kind {
                    SegmentKind::Intro => "Skip Intro",
                    SegmentKind::Outro => "Skip Credits",
                };
                overlay_corner(
                    button("skip-segment", label)
                        .lg()
                        .tooltip_with_action(label, &SkipSegment, Some(CONTEXT))
                        .on_click(cx.listener(|this, _, window, cx| this.skip_segment(window, cx))),
                )
            });
        let info = self.info.as_ref().map(|groups| {
            let close = round_icon(
                "player-info-close",
                Icon::new(assets::IconName::Close),
                "Close",
            )
            .icon_xs()
            .on_click(cx.listener(|this, _, window, cx| {
                this.toggle_playback_info(&TogglePlaybackInfo, window, cx)
            }));
            info_panel(groups, close)
        });
        let up_next = self.up_next().map(|next| {
            let left = (self.playback.duration - self.playback.time).max(0.).ceil() as u64;
            let play = Box::new(
                cx.listener(|this, _, window, cx| this.play_next_now(&PlayNext, window, cx)),
            );
            let cancel = Box::new(cx.listener(|this, _, window, cx| {
                this.playback.next_cancelled = true;
                this.refocus(window, cx);
            }));
            up_next_card(next.episode_label(), left, play, cancel, cx)
        });

        // under every overlay, so the chrome, banners and cards keep their own clicks
        let click_layer = (self.playback.error.is_none() && self.pip.is_none()).then(|| {
            video_surface("video-click")
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    if event.click_count() >= 2 {
                        // the first click of the pair paused; undo it, then go fullscreen
                        this.pause_toggle(window, cx);
                        this.fullscreen_toggle(window, cx);
                    } else {
                        this.pause_toggle(window, cx);
                    }
                }))
                .on_scroll(cx.listener(|this, event: &ScrollEvent, window, cx| {
                    let direction = match event.delta {
                        ScrollDelta::Lines(lines) if lines.y > 0. => 1,
                        ScrollDelta::Lines(lines) if lines.y < 0. => -1,
                        ScrollDelta::Lines(_) => 0,
                        ScrollDelta::Pixels(pixels) => {
                            wheel_step(&mut this.wheel, pixels.y.as_f32())
                        }
                    };
                    if direction != 0 {
                        this.nudge_volume(direction > 0, window, cx);
                    }
                }))
        });

        v_flex()
            .id("player")
            .key_context(if self.playback.sync.is_some() {
                SYNC_CONTEXT
            } else {
                CONTEXT
            })
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &TogglePause, window, cx| {
                if this.surface_key(window, cx) {
                    this.pause_toggle(window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &RevealControls, window, cx| {
                if this.controls_visible || this.playback.error.is_some() {
                    cx.propagate(); // on to the app's Tab
                } else {
                    this.show_controls(window, cx);
                }
            }))
            // an open menu passes left/right on when it has no submenu to move to
            .on_action(cx.listener(|this, _: &SeekBack, window, cx| {
                if !this.menu_showing(window) {
                    this.seek_step(false, false, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SeekForward, window, cx| {
                if !this.menu_showing(window) {
                    this.seek_step(true, false, window, cx)
                }
            }))
            .on_action(cx.listener(|this, _: &SeekBackLong, window, cx| {
                this.seek_step(false, true, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SeekForwardLong, window, cx| {
                this.seek_step(true, true, window, cx)
            }))
            .on_action(cx.listener(Self::seek_back_nudge))
            .on_action(cx.listener(Self::seek_forward_nudge))
            .on_action(cx.listener(Self::frame_back))
            .on_action(cx.listener(Self::frame_forward))
            .on_action(cx.listener(Self::toggle_mute))
            .on_action(cx.listener(|this, _: &ToggleFullscreen, window, cx| {
                this.fullscreen_toggle(window, cx)
            }))
            .on_action(cx.listener(Self::escape))
            .on_action(cx.listener(|this, action: &PlayNext, window, cx| {
                if this.surface_key(window, cx) {
                    this.play_next_now(action, window, cx)
                }
            }))
            .on_action(
                cx.listener(|this, _: &VolumeUp, window, cx| this.nudge_volume(true, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &VolumeDown, window, cx| {
                    this.nudge_volume(false, window, cx)
                }),
            )
            .on_action(cx.listener(Self::cycle_audio))
            .on_action(cx.listener(Self::cycle_subtitle))
            .on_action(cx.listener(Self::toggle_subtitle_action))
            .on_action(cx.listener(|this, _: &SpeedUp, window, cx| this.step_speed(1, window, cx)))
            .on_action(
                cx.listener(|this, _: &SpeedDown, window, cx| this.step_speed(-1, window, cx)),
            )
            .on_action(cx.listener(Self::speed_reset))
            .on_action(cx.listener(Self::chapter_prev))
            .on_action(cx.listener(Self::chapter_next))
            .on_action(cx.listener(|this, _: &SubDelayLater, window, cx| {
                this.adjust_sub_delay(SUB_DELAY_STEP, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SubDelayEarlier, window, cx| {
                this.adjust_sub_delay(-SUB_DELAY_STEP, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SubDelayLaterLong, window, cx| {
                this.adjust_sub_delay(SUB_DELAY_STEP_LONG, window, cx)
            }))
            .on_action(cx.listener(|this, _: &SubDelayEarlierLong, window, cx| {
                this.adjust_sub_delay(-SUB_DELAY_STEP_LONG, window, cx)
            }))
            .on_action(cx.listener(Self::toggle_sync_action))
            .on_action(cx.listener(Self::sync_align))
            .on_action(cx.listener(Self::sync_previous))
            .on_action(cx.listener(Self::sync_next))
            .on_action(cx.listener(|this, _: &AudioDelayLater, window, cx| {
                this.adjust_audio_delay(AUDIO_DELAY_STEP, window, cx)
            }))
            .on_action(cx.listener(|this, _: &AudioDelayEarlier, window, cx| {
                this.adjust_audio_delay(-AUDIO_DELAY_STEP, window, cx)
            }))
            .on_action(
                cx.listener(|this, _: &SkipSegment, window, cx| this.skip_segment(window, cx)),
            )
            .on_action(cx.listener(Self::previous_episode))
            .on_action(cx.listener(Self::next_episode))
            .on_action(cx.listener(Self::toggle_playback_info))
            .on_action(cx.listener(Self::screenshot))
            .on_action(cx.listener(Self::cycle_shaders))
            .when(SUPPORTS_PIP, |this| {
                this.on_action(cx.listener(Self::toggle_pip))
            })
            .size_full()
            .relative()
            .justify_between()
            .text_color(overlay::WHITE)
            // video is in PiP; window is see-through, so cover it
            .when(self.pip.is_some(), |this| this.bg(overlay::black(1.)))
            .on_mouse_move(cx.listener(|this, _, window, cx| {
                if this.controls_visible {
                    // Only the wait changes; pointer movement does not need a redraw.
                    this.arm_hide(window, cx);
                } else {
                    this.show_controls(window, cx);
                }
            }))
            .children(click_layer)
            .children(error)
            .children(in_pip)
            .children(buffering)
            .children(
                self.hud
                    .clone()
                    .map(|message| overlay_announcement("player-hud", message)),
            )
            // stays up until closed (x or i), independent of the controls
            .children(info)
            .children(up_next)
            .children(skip)
            .children(strip)
            .when_some(chrome, |this, (top, bottom)| this.child(top).child(bottom))
    }
}

#[cfg(test)]
mod tests {
    use super::wheel_step;

    #[test]
    fn a_trackpad_swipe_steps_once_per_forty_pixels() {
        let mut carry = 0.;
        let steps: i32 = (0..20).map(|_| wheel_step(&mut carry, 4.)).sum();
        assert_eq!(steps, 2);
    }

    #[test]
    fn reversing_direction_starts_over() {
        let mut carry = 0.;
        assert_eq!(wheel_step(&mut carry, 39.), 0);
        assert_eq!(wheel_step(&mut carry, -39.), 0);
        assert_eq!(wheel_step(&mut carry, -1.), -1);
    }
}
