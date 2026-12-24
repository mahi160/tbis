//! Titled page section: semibold heading over its body.

use gpui_kit::component::v_flex;
use gpui_kit::*;

/// `note` sits at the far end of the heading row; at body size it adds no height.
pub fn section(
    title: impl Into<SharedString>,
    note: Option<AnyElement>,
    body: impl IntoElement,
) -> AnyElement {
    let heading = super::typography::section_heading(title.into());
    v_flex()
        .gap(crate::design::gap::group())
        .child(super::layout::header_row(heading, div().children(note)))
        .child(body)
        .into_any_element()
}
