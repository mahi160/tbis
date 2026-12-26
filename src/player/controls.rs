//! Player actions and control visibility. The `Render` impl with its overlays is in
//! `view`, the top and bottom bars in `chrome`, the info readouts in `info` and media
//! keys in `remote`.

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::notification::Notification;
use gpui_kit::component::slider::SliderEvent;
use gpui_kit::*;

use crate::config::SeekSteps;
use crate::mpv::TrackKind;
use crate::shaders::ShaderProfile;

use super::clock::format_time;
use super::logged;
mod chrome;
mod info;
mod remote;
mod view;

use info::INFO_EVERY;
pub(super) use info::StaticInfo;

use super::{
    ChapterNext, ChapterPrev, CycleAudio, CycleShaders, CycleSubtitle, Escape, FrameBack,
    FrameForward, HIDE_CONTROLS_AFTER, NextEpisode, PlayNext, PlayerView, PreviousEpisode,
    Screenshot, SeekBackNudge, SeekForwardNudge, SpeedReset, ToggleMute, TogglePip,
    TogglePlaybackInfo, ToggleSubtitle, VOLUME_STEP, hide_cursor,
};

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
                self.with_mpv("seek", |mpv| {
                    mpv.seek(value.end() as f64 * self.playback.duration)
                });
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
        self.with_mpv("set_pause", |mpv| mpv.set_pause(!self.paused));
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
        self.flash(format!("{sign}{seconds} s"), cx);
        self.show_controls(window, cx);
    }

    /// `seek_step` without the Player window, for PiP's keys.
    pub(super) fn seek_by_step(&self, forward: bool, long: bool, cx: &App) {
        let steps = cx.global::<SeekSteps>();
        let seconds = f64::from(if long { steps.long } else { steps.short });
        self.with_mpv("seek_by", |mpv| {
            mpv.seek_by(if forward { seconds } else { -seconds })
        });
    }

    fn seek_back_nudge(&mut self, _: &SeekBackNudge, window: &mut Window, cx: &mut Context<Self>) {
        self.with_mpv("seek_by", |mpv| mpv.seek_by(-5.));
        self.show_controls(window, cx);
    }

    fn seek_forward_nudge(
        &mut self,
        _: &SeekForwardNudge,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.with_mpv("seek_by", |mpv| mpv.seek_by(5.));
        self.show_controls(window, cx);
    }

    fn frame_back(&mut self, _: &FrameBack, window: &mut Window, cx: &mut Context<Self>) {
        self.with_mpv("frame_step", |mpv| mpv.frame_step(false));
        self.show_controls(window, cx);
    }

    fn frame_forward(&mut self, _: &FrameForward, window: &mut Window, cx: &mut Context<Self>) {
        self.with_mpv("frame_step", |mpv| mpv.frame_step(true));
        self.show_controls(window, cx);
    }

    fn toggle_mute(&mut self, _: &ToggleMute, window: &mut Window, cx: &mut Context<Self>) {
        self.with_mpv("set_mute", |mpv| mpv.set_mute(!self.muted));
        let message = if self.muted { "Unmuted" } else { "Muted" };
        self.flash(message.into(), cx);
        self.refocus(window, cx);
    }

    /// Actual volume updates come back through `PlayerEvent::Volume`, as with slider drags.
    fn nudge_volume(&mut self, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.with_mpv("set_volume", |mpv| {
            let volume = if up {
                (self.volume + VOLUME_STEP).min(100.)
            } else {
                (self.volume - VOLUME_STEP).max(0.)
            };
            mpv.set_volume(volume)
        });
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
        self.mpv.as_ref()?.number("sub-delay")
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
            .entry(self.playback.about.source.id.clone())
            .or_default()
            .subtitle_delay = Some(delay);
        if self.playback.sync.is_none() {
            self.flash(format!("Subtitle sync: {delay:+.1} s"), cx);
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
        let Some(delay) = mpv.number("audio-delay") else {
            crate::log::write("failed to read audio-delay");
            return;
        };
        self.audio_delay = delay;
        self.flash(format!("Audio sync: {delay:+.1} s"), cx);
        self.show_controls(window, cx);
    }

    /// Shows `message` in the banner for a moment; a newer message replaces it.
    pub(super) fn flash(&mut self, message: String, cx: &mut Context<Self>) {
        self.hud = Some(message.into());
        self._hud = cx.spawn(async move |this, cx| {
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
        self.flash(format!("{}\u{d7}", self.speed), cx);
        self.show_controls(window, cx);
    }

    /// `SPEEDS[2]` is `1.` -- the fallback if `self.speed` somehow isn't in the list.
    fn step_speed(&mut self, direction: i32, window: &mut Window, cx: &mut Context<Self>) {
        let current = SPEEDS.iter().position(|&s| s == self.speed).unwrap_or(2);
        let next = (current as i32 + direction).clamp(0, SPEEDS.len() as i32 - 1) as usize;
        self.set_speed(SPEEDS[next]);
        self.flash(format!("{}\u{d7}", self.speed), cx);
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
        // in PiP the card is over there, not here to be dismissed
        if self.up_next().is_some() && self.pip.is_none() {
            self.playback.about.next_cancelled = true;
        } else if window.is_fullscreen() {
            window.toggle_fullscreen();
        }
        self.show_controls(window, cx);
    }

    /// Switches to the Episode before this one; this one is reported, not marked played.
    pub(super) fn previous_episode(
        &mut self,
        _: &PreviousEpisode,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(previous) = self.playback.about.previous.clone() {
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
        if let Some(next) = self.playback.about.next.clone() {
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
        let name = match &self.playback.about.subtitle {
            Some(episode) => format!("{} {episode}", self.playback.about.title),
            None => self.playback.about.title.to_string(),
        };
        // position as h-mm-ss: `:` and `/` are not filename-safe on macOS
        let at = format_time(self.playback.time).replace(':', "-");
        // Windows disallows these characters; `/` and `:` also break macOS names.
        let file =
            format!("{name} {at}.png").replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
        // no Pictures folder: a relative path would land in the working directory
        let result = dirs::picture_dir()
            .ok_or_else(|| "no Pictures folder".to_string())
            .and_then(|pictures| {
                let dir = pictures.join("tbis");
                std::fs::create_dir_all(&dir).map_err(|err| err.to_string())?;
                mpv.screenshot(&dir.join(&file).to_string_lossy())
            });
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

    pub(super) fn play_next_now(
        &mut self,
        _: &PlayNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
