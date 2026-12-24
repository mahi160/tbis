//! Search events and focus for `AppView`: the title-bar field and the recent list are
//! one interaction, open while focus is in either.

use super::*;
use gpui_kit::component::input::IndentInline;

/// Where Search sits among the detail pages.
#[derive(Default)]
pub(super) struct SearchLayer {
    /// How many pages lie under Search. Pages above it were opened from its results,
    /// which suspends it until Back returns there.
    pub(super) depth: usize,
    /// The depth it was raised from, over one of those pages, with the same query.
    raised_from: Option<usize>,
}

impl SearchLayer {
    /// Brings Search over `pages` detail pages.
    pub(super) fn raise(&mut self, pages: usize, has_query: bool) {
        if pages > self.depth && has_query {
            // raised again from higher up: the first place is still the way back
            self.raised_from.get_or_insert(self.depth);
        }
        self.depth = pages;
    }

    /// Puts a raised Search back under the page it covers, results intact; false when
    /// it wasn't raised, so dismissing it should clear it.
    pub(super) fn lower(&mut self) -> bool {
        let from = self.raised_from.take();
        self.depth = from.unwrap_or(self.depth);
        from.is_some()
    }

    /// The page at `index` left history from under or over Search.
    pub(super) fn removed(&mut self, index: usize) {
        if index < self.depth {
            self.depth -= 1;
        }
        if let Some(from) = &mut self.raised_from
            && index < *from
        {
            *from -= 1;
        }
        // nothing left between the two places
        self.raised_from = self.raised_from.filter(|from| *from < self.depth);
    }

    /// The query changed, so there are no earlier results to go back to.
    pub(super) fn forget(&mut self) {
        self.raised_from = None;
    }
}

impl AppView {
    pub(super) fn on_search_input(
        &mut self,
        input: &Entity<InputState>,
        event: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // editing or clearing the query drops the results a pending Play came from
        if matches!(event, InputEvent::Change) {
            self.invalidate_navigation();
        }
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        match event {
            InputEvent::Change => {
                main.search_layer.forget();
                let query = input.read(cx).value();
                main.search
                    .update(cx, |search, cx| search.set_query(&query, cx));
                if !main.search_shown(cx) {
                    main.refresh_shown_if_stale(cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                let recent = main.search.read(cx).recent_focus();
                if !recent.contains_focused(window, cx) {
                    main.search_open = false;
                    if !main.search_shown(cx) {
                        main.refresh_shown_if_stale(cx);
                    }
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => {
                main.search.update(cx, |search, cx| search.remember(cx));
            }
            _ => {}
        }
    }

    pub(super) fn on_search_event(
        &mut self,
        search: &Entity<SearchView>,
        event: &SearchEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            SearchEvent::Pick(query) => {
                let Screen::Main(main) = &mut self.screen else {
                    return;
                };
                // set_value emits no Change, so run the query directly
                main.search_input.update(cx, |input, cx| {
                    input.set_value(query.clone(), window, cx);
                    input.focus(window, cx);
                });
                main.search_open = true;
                search.update(cx, |search, cx| search.set_query(query, cx));
                cx.notify();
            }
            SearchEvent::Leave => {
                let Screen::Main(main) = &mut self.screen else {
                    return;
                };
                main.search_open = true;
                main.search_input
                    .update(cx, |input, cx| input.focus(window, cx));
                cx.notify();
            }
            SearchEvent::RecentChanged(recent) => {
                // cleared: the focused button leaves with the list, so go back to the field
                if recent.is_empty()
                    && let Screen::Main(main) = &self.screen
                {
                    main.search_input
                        .update(cx, |input, cx| input.focus(window, cx));
                }
                self.config.recent_searches = recent.clone();
                self.save_preferences("recent searches");
                cx.notify();
            }
        }
    }

    /// Closes Search once focus has left the recent list for anything but the field.
    pub(super) fn on_recent_focus_out(
        &mut self,
        _: FocusOutEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // focus listeners run while gpui draws, where a notify is lost and the closed
        // list would stay on screen
        cx.defer_in(window, |this, window, cx| {
            let Screen::Main(main) = &mut this.screen else {
                return;
            };
            let recent = main.search.read(cx).recent_focus();
            // an inactive window also reports focus out, with focus still in the list
            if !recent.contains_focused(window, cx)
                && !main.search_input.focus_handle(cx).is_focused(window)
            {
                main.search_open = false;
                if !main.search_shown(cx) {
                    main.refresh_shown_if_stale(cx);
                }
                cx.notify();
            }
        });
    }

    /// Tab from the field goes into the results, or the recent list. The default order
    /// stops on the account button first, which would close the list.
    pub(super) fn tab_from_search(
        &mut self,
        _: &IndentInline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Screen::Main(main) = &self.screen else {
            return;
        };
        if !matches!(main.visible(cx), Visible::Search) {
            cx.propagate();
            return;
        }
        if main.searching(cx) {
            match main.search.read(cx).first_result().cloned() {
                Some(results) => results.focus(window, cx),
                None => cx.propagate(),
            }
            return;
        }
        let recent = main.search.read(cx).recent_focus().clone();
        recent.focus(window, cx);
        window.focus_next(cx);
    }
}

#[cfg(test)]
mod tests {
    use super::SearchLayer;

    /// A result's page is open over Search, and `cmd-F` raises Search over it.
    fn raised() -> SearchLayer {
        let mut layer = SearchLayer::default();
        layer.raise(1, true);
        layer
    }

    #[test]
    fn dismissing_a_raised_search_keeps_the_results_for_the_next_back() {
        let mut layer = raised();
        assert_eq!(layer.depth, 1);
        // raised again over a page opened from it, and once more in place
        layer.raise(2, true);
        layer.raise(2, true);

        assert!(layer.lower());
        assert_eq!(layer.depth, 0);
        // back at its own place, the next dismissal clears it
        assert!(!layer.lower());
    }

    #[test]
    fn a_changed_query_or_no_results_underneath_dismisses_as_before() {
        let mut changed = raised();
        changed.forget();
        assert!(!changed.lower());

        let mut empty = SearchLayer::default();
        empty.raise(1, false);
        assert!(!empty.lower());
        assert_eq!(empty.depth, 1);
    }

    #[test]
    fn a_page_removed_from_history_keeps_search_between_the_same_pages() {
        let mut layer = SearchLayer::default();
        // raised over two pages opened from results at the bottom
        layer.raise(2, true);
        layer.removed(0);
        assert_eq!(layer.depth, 1);
        assert!(layer.lower());
        assert_eq!(layer.depth, 0);
        // the only page it was raised over is gone
        layer.raise(1, true);
        layer.removed(0);
        assert_eq!(layer.depth, 0);
        assert!(!layer.lower());
    }
}
