//! The Player's `Render` impl.

use gpui_kit::component::{Icon, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::button::{VegaSize as _, button, round_icon};
use crate::components::subtitle_sync::SYNC_CONTEXT;
use crate::components::video::{
    bottom_bar, info_panel, overlay_announcement, overlay_corner, overlay_spinner, pip_notice,
    playback_error, up_next_card, video_surface,
};
use crate::design::overlay;
use crate::jellyfin::SegmentKind;
use crate::platform::video::SUPPORTS_PIP;

use super::super::{
    AUDIO_DELAY_STEP, AudioDelayEarlier, AudioDelayLater, CONTEXT, PlayNext, PlayerView,
    RevealControls, SUB_DELAY_STEP, SUB_DELAY_STEP_LONG, SeekBack, SeekBackLong, SeekForward,
    SeekForwardLong, SkipSegment, SpeedDown, SpeedUp, SubDelayEarlier, SubDelayEarlierLong,
    SubDelayLater, SubDelayLaterLong, ToggleFullscreen, TogglePause, TogglePip, TogglePlaybackInfo,
    VolumeDown, VolumeUp, fit_video,
};
use super::wheel_step;

impl Render for PlayerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // in PiP, its window sizes the video
        if let Some(mpv) = &self.mpv
            && self.pip.is_none()
        {
            fit_video(&mpv.video_size(), window);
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
        // the countdown is the one playback advances on: after credits it ends before the file
        let offer = self.up_next().zip(self.time_overlays().up_next_left);
        let up_next = offer.filter(|_| self.pip.is_none()).map(|(next, left)| {
            let play = Box::new(
                cx.listener(|this, _, window, cx| this.play_next_now(&PlayNext, window, cx)),
            );
            let cancel = Box::new(cx.listener(|this, _, window, cx| {
                this.playback.about.next_cancelled = true;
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
