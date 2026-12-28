//! Keyboard browsing for sets of cards and rows. A set is one Tab stop: arrows move
//! inside it, Enter opens and Space plays the item the keyboard is on.

use std::rc::Rc;

use gpui_kit::*;

use super::OnClick;
use crate::jellyfin::Item;
use crate::nav::Nav;

actions!(
    browse,
    [MoveLeft, MoveRight, MoveUp, MoveDown, OpenItem, PlayItem]
);

const CONTEXT: &str = "Browse";

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", MoveLeft, Some(CONTEXT)),
        KeyBinding::new("right", MoveRight, Some(CONTEXT)),
        KeyBinding::new("up", MoveUp, Some(CONTEXT)),
        KeyBinding::new("down", MoveDown, Some(CONTEXT)),
        KeyBinding::new("enter", OpenItem, Some(CONTEXT)),
        KeyBinding::new("space", PlayItem, Some(CONTEXT)),
    ]);
}

#[derive(Clone, Copy)]
pub enum Move {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Copy)]
pub enum Key {
    Move(Move),
    Open,
    Play,
}

/// Where the keyboard is in one set of items.
pub struct Cursor {
    focus: FocusHandle,
    /// The item it is on and where that was, for when the item is gone.
    at: Option<(String, usize)>,
    /// The item should be scrolled into view on the next render.
    reveal: bool,
    was_focused: bool,
}

impl Cursor {
    pub fn new(cx: &App) -> Self {
        Self {
            focus: cx.focus_handle().tab_stop(true),
            at: None,
            reveal: false,
            was_focused: false,
        }
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// The position in `ids` of the item the keyboard is on: the same item wherever it
    /// moved, else whatever now stands in its place. `None` when there are no items.
    pub fn index<'a>(&self, ids: impl IntoIterator<Item = &'a str>) -> Option<usize> {
        let mut ids = ids.into_iter();
        // nothing to look for, so no walk through a long grid
        let Some((id, was)) = &self.at else {
            return ids.next().map(|_| 0);
        };
        let mut len = 0;
        for (ix, other) in ids.enumerate() {
            if other == id {
                return Some(ix);
            }
            len = ix + 1;
        }
        (len > 0).then(|| (*was).min(len - 1))
    }

    /// Puts the keyboard on item `id` at `index`, to be scrolled into view.
    pub fn set(&mut self, id: &str, index: usize) {
        self.at = Some((id.to_string(), index));
        self.reveal = true;
    }

    /// Back to the first item, e.g. for a new list.
    pub fn clear(&mut self) {
        self.at = None;
    }

    /// Scroll to the item again, e.g. after a reflow.
    pub fn reveal_next(&mut self) {
        self.reveal = true;
    }

    /// Call once per render: whether to scroll to the item now, which is after a move
    /// and when the keyboard arrives.
    pub fn take_reveal(&mut self, window: &Window) -> bool {
        let focused = self.focus.is_focused(window);
        let due = (self.reveal || !self.was_focused) && self.shown(window);
        self.was_focused = focused;
        self.reveal = false;
        due
    }

    /// Whether to draw the item as focused: only for a keyboard user.
    pub fn shown(&self, window: &Window) -> bool {
        self.focus.is_focused(window) && window.last_input_was_keyboard()
    }
}

/// The open and play clicks for `item`, at `at` in a set: each puts the keyboard's
/// `cursor` on it, then emits its `Nav`.
pub fn picks<V: EventEmitter<Nav>>(
    cursor: impl Fn(&mut V) -> &mut Cursor + Clone + 'static,
    at: usize,
    item: Rc<Item>,
    cx: &mut Context<V>,
) -> [OnClick; 2] {
    let navs: [fn(Item) -> Nav; 2] = [Nav::Open, Nav::Play];
    navs.map(|nav| {
        let (cursor, item) = (cursor.clone(), item.clone());
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            cursor(this).set(&item.id, at);
            cx.emit(nav(Item::clone(&item)))
        })) as OnClick
    })
}

/// The neighbour of `ix` among `len` items in rows of `columns`; `None` past an edge.
/// Left and Right follow reading order. One row is `columns == len`.
pub fn step(ix: usize, len: usize, columns: usize, to: Move) -> Option<usize> {
    let columns = columns.max(1);
    match to {
        Move::Left => ix.checked_sub(1),
        Move::Right => (ix + 1 < len).then_some(ix + 1),
        Move::Up => ix.checked_sub(columns),
        // the last row may be short: land on its last item
        Move::Down => {
            (ix / columns < len.saturating_sub(1) / columns).then(|| (ix + columns).min(len - 1))
        }
    }
}

/// Wraps a set of items as its one Tab stop; `on_key` gets the keys pressed on it.
/// Keys pressed on a control inside stay that control's own.
pub fn group(
    id: impl Into<ElementId>,
    cursor: &Cursor,
    on_key: impl Fn(Key, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    type OnKey = Rc<dyn Fn(Key, &mut Window, &mut App)>;
    fn on<A: Action>(
        element: Stateful<Div>,
        key: Key,
        focus: &FocusHandle,
        on_key: &OnKey,
    ) -> Stateful<Div> {
        let (focus, on_key) = (focus.clone(), on_key.clone());
        element.on_action(move |_: &A, window, cx| {
            if focus.is_focused(window) {
                on_key(key, window, cx);
            } else {
                cx.propagate();
            }
        })
    }
    let on_key: OnKey = Rc::new(on_key);
    let focus = &cursor.focus;
    // a role gives the focused group a node, for the item under the cursor to sit in
    let mut group = div().id(id).role(Role::Group);
    group = group.key_context(CONTEXT).track_focus(focus);
    group = on::<MoveLeft>(group, Key::Move(Move::Left), focus, &on_key);
    group = on::<MoveRight>(group, Key::Move(Move::Right), focus, &on_key);
    group = on::<MoveUp>(group, Key::Move(Move::Up), focus, &on_key);
    group = on::<MoveDown>(group, Key::Move(Move::Down), focus, &on_key);
    group = on::<OpenItem>(group, Key::Open, focus, &on_key);
    on::<PlayItem>(group, Key::Play, focus, &on_key)
}

/// The offset along one axis that shows `start..end` (content coordinates) in a view
/// `length` long, `margin` clear of its edges; moves no further than needed.
pub(super) fn revealed(
    offset: Pixels,
    start: Pixels,
    end: Pixels,
    length: Pixels,
    margin: Pixels,
) -> Pixels {
    let offset = if start < margin - offset {
        margin - start
    } else if end > length - margin - offset {
        length - margin - end
    } else {
        offset
    };
    offset.min(px(0.))
}

/// Scrolls `scroll` just enough along `axis` to show its direct child `ix`.
pub fn reveal_child(scroll: &ScrollHandle, ix: usize, axis: Axis, margin: Pixels) {
    let Some(child) = scroll.bounds_for_item(ix) else {
        return;
    };
    let (view, mut offset) = (scroll.bounds(), scroll.offset());
    // a scroller's own children are measured unscrolled
    match axis {
        Axis::Horizontal => {
            let start = child.left() - view.left();
            let end = start + child.size.width;
            offset.x = revealed(offset.x, start, end, view.size.width, margin);
        }
        Axis::Vertical => {
            let start = child.top() - view.top();
            let end = start + child.size.height;
            offset.y = revealed(offset.y, start, end, view.size.height, margin);
        }
    }
    scroll.set_offset(offset);
}

/// Scrolls `page` down or up just enough to show child `ix` of `list`, a list inside it.
pub fn reveal_nested(page: &ScrollHandle, list: &ScrollHandle, ix: usize, margin: Pixels) {
    let Some(child) = list.bounds_for_item(ix) else {
        return;
    };
    let (view, mut offset) = (page.bounds(), page.offset());
    // deeper elements are measured as scrolled, so take the scroll back out
    let start = child.top() - view.top() - offset.y;
    let end = start + child.size.height;
    offset.y = revealed(offset.y, start, end, view.size.height, margin);
    page.set_offset(offset);
}

#[cfg(test)]
mod tests {
    use super::{Move, revealed, step};
    use gpui_kit::px;

    #[test]
    fn arrows_stay_inside_a_grid_with_a_short_last_row() {
        // 7 items in rows of 3: [0 1 2] [3 4 5] [6]
        let go = |ix, to| step(ix, 7, 3, to);
        assert_eq!(go(0, Move::Left), None);
        assert_eq!(go(3, Move::Left), Some(2));
        assert_eq!(go(2, Move::Right), Some(3));
        assert_eq!(go(6, Move::Right), None);
        assert_eq!(go(1, Move::Up), None);
        assert_eq!(go(4, Move::Up), Some(1));
        assert_eq!(go(1, Move::Down), Some(4));
        assert_eq!(go(5, Move::Down), Some(6));
        assert_eq!(go(6, Move::Down), None);
    }

    #[test]
    fn one_row_has_no_up_or_down() {
        assert!(step(2, 5, 5, Move::Up).is_none());
        assert!(step(2, 5, 5, Move::Down).is_none());
    }

    #[test]
    fn revealing_scrolls_only_as_far_as_needed() {
        let show = |offset: f32, start: f32| {
            revealed(px(offset), px(start), px(start + 100.), px(500.), px(20.))
        };
        // already in view
        assert_eq!(show(0., 200.), px(0.));
        // past the far edge, then back past the near one
        assert_eq!(show(0., 600.), px(-220.));
        assert_eq!(show(-500., 200.), px(-180.));
        // the first item never leaves a gap before it
        assert_eq!(show(-300., 0.), px(0.));
    }
}
