//! A titled card row that scrolls sideways and pages with arrow buttons.

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;

use super::layout::{header_row, scroll_row};
use crate::design::{gap, page};

/// A titled row of cards that scrolls sideways, with previous and next page buttons.
/// `notice`, e.g. why a reload failed, sits under the heading.
pub fn paged_row(
    id: impl Into<ElementId>,
    heading: impl IntoElement,
    notice: Option<AnyElement>,
    scroll: &ScrollHandle,
    cards: Vec<AnyElement>,
    previous: AnyElement,
    next: AnyElement,
) -> Div {
    v_flex()
        .gap(gap::item())
        .child(
            header_row(
                heading,
                h_flex().gap(gap::tight()).child(previous).child(next),
            )
            .px(page()),
        )
        .children(notice.map(|notice| div().px(page()).child(notice)))
        .child(scroll_row(id, scroll, cards))
}

/// A row with no cards to show, only why.
pub fn failed_row(heading: impl IntoElement, notice: AnyElement) -> Div {
    v_flex()
        .gap(gap::item())
        .px(page())
        .child(heading)
        .child(notice)
}
