//! Clickable list rows (shadcn Item): the one radius, body text, `hover:bg-muted`;
//! item-gap spacing, Xs rows tight vertically.

use gpui_kit::component::h_flex;
use gpui_kit::*;

use crate::design::{color, gap, overlay, radius, text};

pub enum ItemSize {
    Sm,
    Xs,
}

/// Marks a row the keyboard is on; every row keeps the 1px, so nothing moves.
pub fn focus_frame(row: Stateful<Div>, focused: bool, cx: &App) -> Stateful<Div> {
    let (hover, ring) = (color::hover(cx), color::ring(cx));
    let row = row.border_1().border_color(overlay::CLEAR);
    if focused {
        row.bg(hover).border_color(ring)
    } else {
        row
    }
}

/// A row that is its own Tab stop, ringed while the keyboard is on it.
pub fn tab_stop(row: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let ring = color::ring(cx);
    focus_frame(row, false, cx)
        .tab_index(0)
        .focus_visible(move |this| this.border_color(ring))
}

/// Hoverable item row; callers add content and click handling.
pub fn item(id: impl Into<ElementId>, size: ItemSize, cx: &App) -> Stateful<Div> {
    let py = match size {
        ItemSize::Sm => gap::item(),
        ItemSize::Xs => gap::tight(),
    };
    let hover = color::hover(cx);
    h_flex()
        .id(id)
        .gap(gap::item())
        .px(gap::item())
        .py(py)
        .rounded(radius::base())
        .text_size(text::body())
        .cursor_pointer()
        .hover(move |this| this.bg(hover))
}
