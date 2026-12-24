//! A long list of equal-height rows inside a scrolling page that builds only the rows in
//! view. The page keeps its one scroller; gpui's `uniform_list` would nest another.

use std::cell::Cell;
use std::ops::Range;
use std::panic::Location;
use std::rc::Rc;

use gpui_kit::*;

use super::browse::revealed;

/// Where the list was last drawn, in the page's content.
#[derive(Clone, Copy)]
struct Placed {
    top: Pixels,
    row: Pixels,
    gap: Pixels,
}

/// Kept by the view, to scroll to a row that may not be built.
#[derive(Clone, Default)]
pub struct RowsHandle(Rc<Cell<Option<Placed>>>);

impl RowsHandle {
    /// Scrolls `page` down or up just enough to show row `ix`; does nothing until the
    /// list has been drawn once.
    pub fn reveal(&self, page: &ScrollHandle, ix: usize, margin: Pixels) {
        let Some(Placed { top, row, gap }) = self.0.get() else {
            return;
        };
        let start = top + (row + gap) * ix;
        let mut offset = page.offset();
        offset.y = revealed(
            offset.y,
            start,
            start + row,
            page.bounds().size.height,
            margin,
        );
        page.set_offset(offset);
    }
}

type RenderRow = Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>;

pub struct WindowedRows {
    page: ScrollHandle,
    handle: RowsHandle,
    count: usize,
    keep: Option<usize>,
    gap: Pixels,
    render: RenderRow,
}

/// `count` rows of one height, `gap` apart, inside the scrolling `page`. Row `keep` is
/// built even out of view, so a focused control in it survives scrolling.
pub fn windowed_rows(
    page: &ScrollHandle,
    handle: &RowsHandle,
    count: usize,
    keep: Option<usize>,
    gap: Pixels,
    render: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
) -> WindowedRows {
    WindowedRows {
        page: page.clone(),
        handle: handle.clone(),
        count,
        keep,
        gap,
        render: Box::new(render),
    }
}

/// The rows touching `from..to`, measured from the list's top.
fn visible(from: Pixels, to: Pixels, stride: Pixels, count: usize) -> Range<usize> {
    if stride <= px(0.) || to <= from {
        return 0..0;
    }
    let first = (from / stride).floor().max(0.) as usize;
    let end = (to / stride).ceil().max(0.) as usize;
    first.min(count)..end.min(count)
}

impl IntoElement for WindowedRows {
    type Element = Self;

    fn into_element(self) -> Self {
        self
    }
}

impl Element for WindowedRows {
    /// One row's height.
    type RequestLayoutState = Pixels;
    type PrepaintState = Vec<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Pixels) {
        let row = match self.count {
            0 => px(0.),
            _ => {
                let space = size(AvailableSpace::MinContent, AvailableSpace::MinContent);
                (self.render)(0, window, cx)
                    .layout_as_root(space, window, cx)
                    .height
            }
        };
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = ((row + self.gap) * self.count - self.gap * self.count.min(1)).into();
        (window.request_layout(style, [], cx), row)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        row: &mut Pixels,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        self.handle.0.set(Some(Placed {
            top: bounds.top() - self.page.bounds().top() - self.page.offset().y,
            row: *row,
            gap: self.gap,
        }));
        let stride = *row + self.gap;
        let mask = window.content_mask().bounds;
        let shown = visible(
            mask.top() - bounds.top(),
            mask.bottom() - bounds.top(),
            stride,
            self.count,
        );
        let kept = self
            .keep
            .filter(|ix| *ix < self.count && !shown.contains(ix));
        let space = size(
            AvailableSpace::Definite(bounds.size.width),
            AvailableSpace::MinContent,
        );
        // in list order, which is also the Tab order
        let before = kept.filter(|ix| *ix < shown.start);
        let after = kept.filter(|ix| *ix >= shown.end);
        before
            .into_iter()
            .chain(shown)
            .chain(after)
            .map(|ix| {
                let mut element = div()
                    .w(bounds.size.width)
                    .child((self.render)(ix, window, cx))
                    .into_any_element();
                element.layout_as_root(space, window, cx);
                let origin = point(bounds.left(), bounds.top() + stride * ix);
                element.prepaint_at(origin, window, cx);
                element
            })
            .collect()
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Pixels,
        rows: &mut Vec<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        for row in rows {
            row.paint(window, cx);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::visible;
    use gpui_kit::px;

    #[test]
    fn only_rows_in_view_are_built() {
        let shown = |from: f32, to: f32| visible(px(from), px(to), px(100.), 50);
        // the list starts half way down the view
        assert_eq!(shown(-300., 300.), 0..3);
        // scrolled into the middle, rows partly in view included
        assert_eq!(shown(950., 1550.), 9..16);
        // the end, and past it
        assert_eq!(shown(4800., 5400.), 48..50);
        assert_eq!(shown(6000., 6600.), 50..50);
        // still below the view
        assert!(shown(-900., -300.).is_empty());
    }
}
