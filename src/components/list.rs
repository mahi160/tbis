//! Clickable list rows (shadcn Item): the one radius, body text, `hover:bg-muted`;
//! item-gap spacing, Xs rows tight vertically.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::layout::header_row;
use super::typography::section_heading;
use crate::design::{color, gap, overlay, radius, size, text};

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

/// Says what a card or row is to a screen reader. `focused` is the one the keyboard is on
/// inside a group that holds the real focus.
pub fn named(
    element: Stateful<Div>,
    name: impl Into<SharedString>,
    focused: bool,
) -> Stateful<Div> {
    let element = element.role(Role::Button).aria_label(name.into());
    if focused {
        element.aria_active_descendant().aria_selected(true)
    } else {
        element
    }
}

/// A row that is its own Tab stop, ringed while the keyboard is on it.
pub fn tab_stop(row: Stateful<Div>, cx: &App) -> Stateful<Div> {
    let ring = color::ring(cx);
    focus_frame(row, false, cx)
        .tab_index(0)
        .focus_visible(move |this| this.border_color(ring))
}

/// Rows stacked a gap apart.
pub fn stack(rows: impl IntoIterator<Item = impl IntoElement>) -> Div {
    v_flex().gap(gap::item()).children(rows)
}

/// Recent searches under their heading and `clear`; `focus` holds the list's controls.
pub fn recent_list(
    focus: &FocusHandle,
    clear: impl IntoElement,
    queries: impl IntoIterator<Item = impl IntoElement>,
) -> AnyElement {
    v_flex()
        .track_focus(focus)
        // a press between the controls leaves focus in the search field
        .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
        .max_w(size::list_max_w())
        .gap(gap::item())
        .child(header_row(section_heading("Recent searches"), clear))
        .children(queries)
        .into_any_element()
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
