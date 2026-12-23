//! Search events and focus for `AppView`: the title-bar field and the recent list are
//! one interaction, open while focus is in either.

use super::*;
use gpui_kit::component::input::IndentInline;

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
                let query = input.read(cx).value();
                main.search
                    .update(cx, |search, cx| search.set_query(&query, cx));
                cx.notify();
            }
            InputEvent::Blur => {
                let recent = main.search.read(cx).recent_focus();
                if !recent.contains_focused(window, cx) {
                    main.search_open = false;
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
            SearchEvent::RecentChanged(recent) => {
                // cleared: the focused button leaves with the list, so go back to the field
                if recent.is_empty()
                    && let Screen::Main(main) = &self.screen
                {
                    main.search_input
                        .update(cx, |input, cx| input.focus(window, cx));
                }
                self.config.recent_searches = recent.clone();
                self.save_preferences("recent searches", window, cx);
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
                cx.notify();
            }
        });
    }

    /// Tab from the field goes into the recent list. The default order stops on the
    /// account button first, which would close the list.
    pub(super) fn tab_into_recent(
        &mut self,
        _: &IndentInline,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Screen::Main(main) = &self.screen else {
            return;
        };
        if main.searching(cx) || !matches!(main.visible(cx), Visible::Search) {
            cx.propagate();
            return;
        }
        let recent = main.search.read(cx).recent_focus().clone();
        recent.focus(window, cx);
        window.focus_next(cx);
    }
}
