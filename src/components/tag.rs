//! Outline badge (gpui-kit Tag) for ratings and media formats: border, meta text,
//! medium weight, the one radius, recipe height, item-gap padding.

use gpui_kit::component::tag::Tag;
use gpui_kit::component::{Icon, h_flex};
use gpui_kit::*;

use crate::design::{color, gap, icon, overlay, radius, text, tokens};

/// The badge at `size`, before its colors.
fn base(label: impl Into<SharedString>, size: Pixels) -> Tag {
    Styled::h(
        Tag::secondary().outline().rounded(radius::base()),
        text::fit(tokens().badge.height, size),
    )
    .px(gap::item())
    .py(px(0.))
    .text_size(size)
    .font_weight(FontWeight::MEDIUM)
    .child(label.into())
}

pub fn pill(label: impl Into<SharedString>, cx: &App) -> Tag {
    base(label, text::meta())
        .border_color(color::border(cx))
        .text_color(color::foreground(cx))
}

/// `pill` for text over art (the hero): white outline and label, body text.
pub fn overlay_pill(label: impl Into<SharedString>) -> Tag {
    base(label, text::body())
        .bg(overlay::CLEAR)
        .border_color(overlay::white(0.5))
        .text_color(overlay::WHITE)
}

/// Primary-colored star with a one-decimal score.
pub fn star_rating(score: f32, cx: &App) -> Div {
    h_flex()
        .gap(gap::tight())
        .child(
            Icon::new(assets::IconName::Star)
                .size(icon::sm())
                .text_color(color::warning(cx)),
        )
        .child(format!("{score:.1}"))
}
