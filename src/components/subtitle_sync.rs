//! Subtitle timing controls over the video.

use std::cell::Cell;

use gpui_kit::component::{Icon, h_flex, v_flex};
use gpui_kit::*;

use crate::components::button::{VegaSize as _, glass_button, round_icon};
use crate::components::video::video_meta;
use crate::design::overlay::{self, black, white};
use crate::design::{color, font, gap, radius, sp, text};

actions!(
    player,
    [
        SubDelayLater,
        SubDelayEarlier,
        ToggleSubSync,
        SubSyncAlign,
        SubSyncPrevious,
        SubSyncNext
    ]
);

/// The Player while the subtitle sync strip is open; its keys win over the Player's.
pub const SYNC_CONTEXT: &str = "Player SubSync";

/// A subtitle line on the subtitle strip, its start and end as fractions of the strip.
pub struct StripLine {
    pub start: f32,
    pub end: f32,
    pub picked: bool,
}

struct SyncStripDrag(Cell<Option<(Pixels, f64)>>);

pub struct SubtitleStrip {
    pub lines: Vec<StripLine>,
    pub message: Option<SharedString>,
    pub picked_text: Option<SharedString>,
    pub delay: f64,
    pub span: f64,
}

pub fn subtitle_strip(
    view: SubtitleStrip,
    focus: &FocusHandle,
    on_delay: impl Fn(&f64, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let SubtitleStrip {
        lines,
        message,
        picked_text,
        delay,
        span,
    } = view;
    let click = |action: &'static dyn Action| {
        let focus = focus.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            focus.dispatch_action(action, window, cx);
        }
    };
    let icon = |id, name, label, action: &'static dyn Action| {
        round_icon(id, Icon::new(name), label)
            .tooltip_with_action(label, action, Some(SYNC_CONTEXT))
            .on_click(click(action))
    };
    let header = h_flex()
        .gap(gap::item())
        .text_size(text::body())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_color(overlay::TEXT_MUTED)
                .child(picked_text.unwrap_or_default()),
        )
        .child(
            video_meta(
                format!("Delay {delay:+.2} s"),
                font::mono(cx),
                overlay::TEXT_MUTED,
            )
            .text_size(text::meta()),
        )
        .child(
            glass_button("sync-align", "Line starts now")
                .sm()
                .tooltip_with_action("Line starts now", &SubSyncAlign, Some(SYNC_CONTEXT))
                .on_click(click(&SubSyncAlign)),
        )
        .child(
            icon(
                "sync-close",
                assets::IconName::Close,
                "Close",
                &ToggleSubSync,
            )
            .icon_xs(),
        );
    let before = h_flex()
        .gap(gap::tight())
        .child(icon(
            "sync-previous",
            assets::IconName::ChevronLeft,
            "Previous line",
            &SubSyncPrevious,
        ))
        .child(icon(
            "sync-earlier",
            assets::IconName::Minus,
            "Earlier",
            &SubDelayEarlier,
        ));
    let after = h_flex()
        .gap(gap::tight())
        .child(icon(
            "sync-later",
            assets::IconName::Plus,
            "Later",
            &SubDelayLater,
        ))
        .child(icon(
            "sync-next",
            assets::IconName::ChevronRight,
            "Next line",
            &SubSyncNext,
        ));
    let accent = color::primary(cx);
    // Playback can redraw the strip between mouse-down and GPUI's drag threshold.
    let press = window.use_keyed_state("subtitle-sync-press", cx, |_, _| Cell::new(None));
    let strip = div()
        .id("sync-strip")
        .relative()
        .flex_1()
        .h(sp(8.))
        .rounded(radius::base())
        .overflow_hidden()
        .bg(black(0.5))
        .cursor_grab()
        .on_mouse_down(MouseButton::Left, {
            let press = press.clone();
            move |event, _, cx| press.read(cx).set(Some((event.position.x, delay)))
        })
        .on_drag(SyncStripDrag(Cell::new(None)), move |drag, _, _, cx| {
            drag.0.set(press.read(cx).take());
            cx.new(|_| EmptyView)
        })
        .on_drag_move(move |event: &DragMoveEvent<SyncStripDrag>, window, cx| {
            let Some((from, base)) = event.drag(cx).0.get() else {
                return;
            };
            let bounds = event.bounds;
            if bounds.size.width > px(0.) {
                let fraction = |x: Pixels| ((x - bounds.left()) / bounds.size.width).clamp(0., 1.);
                let moved = f64::from(fraction(event.event.position.x) - fraction(from)) * span;
                on_delay(&(base + moved), window, cx);
            }
        })
        .children(lines.into_iter().map(|line| {
            div()
                .absolute()
                .top(gap::tight())
                .bottom(gap::tight())
                .left(relative(line.start))
                .w(relative((line.end - line.start).max(0.)))
                .min_w(px(1.))
                .rounded(radius::base())
                .bg(if line.picked {
                    accent.opacity(0.6)
                } else {
                    white(0.3)
                })
        }))
        .children(message.map(|message| {
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .text_size(text::meta())
                .text_color(overlay::TEXT_MUTED)
                .child(message)
        }))
        // the playhead: a line moves under it when the sync is right
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(0.5))
                .w(sp(0.5))
                .bg(accent),
        );
    v_flex()
        .block_mouse_except_scroll()
        .w_full()
        .gap(gap::item())
        .child(header)
        .child(
            h_flex()
                .gap(gap::tight())
                .child(before)
                .child(strip)
                .child(after),
        )
}
