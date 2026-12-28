//! Moving between tabs and pages for `AppView`: every `Nav` ends up here.

use std::rc::Rc;

use super::*;
use crate::movie::MovieView;
use crate::series::SeriesView;
use crate::stats::StatsPage;

impl AppView {
    pub(super) fn invalidate_navigation(&mut self) {
        self.navigation_generation = self.navigation_generation.wrapping_add(1);
        self.navigation_lookup = Task::ready(());
    }

    pub(super) fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_navigation();
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        main.tab = TABS[index].0;
        main.sync_backdrops(self.config.settings.backdrops.0, cx);
        main.details.truncate(0);
        Self::clear_search(main, window, cx);
        // cmd-1..3 reach here from the recent list, which would otherwise stay up
        main.search_open = false;
        self.focus.focus(window, cx);
        main.refresh_tab_if_stale(cx);
        cx.notify();
    }

    fn clear_search(main: &mut Main, window: &mut Window, cx: &mut App) {
        main.search_layer.forget();
        main.search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        main.search
            .update(cx, |search, cx| search.set_query("", cx));
    }

    /// Every Nav-emitting view (Home/Library/Search rows, Movie/Series detail) routes here.
    pub(super) fn on_nav(&mut self, nav: &Nav, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_navigation();
        let generation = self.navigation_generation;
        match nav {
            Nav::Open(item) => match item.kind {
                Kind::Series => self.open_series(item, window, cx),
                // Episode detail shares the Movie page; Other would be a server data bug
                Kind::Movie | Kind::Episode | Kind::Other => self.open_movie(item, window, cx),
            },
            Nav::Play(item) if item.kind == Kind::Series => {
                let Screen::Main(main) = &self.screen else {
                    return;
                };
                let (api, series) = (main.api.clone(), item.clone());
                self.navigation_lookup = cx.spawn_in(window, async move |this, cx| {
                    let next = api.next_up(&series.id).await;
                    this.update_in(cx, |this, window, cx| {
                        let player_open =
                            matches!(&this.screen, Screen::Main(m) if m.player.is_some());
                        let current = this.navigation_generation;
                        match series_play(generation, current, player_open, next) {
                            SeriesPlay::Ignore => {}
                            SeriesPlay::Play(episode) => this.open_player(&episode, window, cx),
                            SeriesPlay::OpenSeries => this.open_series(&series, window, cx),
                        }
                    })
                    .ok();
                });
            }
            Nav::Play(item) => self.open_player(item, window, cx),
            Nav::Back => {
                let Screen::Main(main) = &mut self.screen else {
                    return;
                };
                let return_focus = main.details.pop();
                main.refresh_after_leaving(cx);
                if let Some(focus) = return_focus {
                    focus.focus(window, cx);
                }
                cx.notify();
            }
        }
    }

    /// Removes only what is on top: Search, else the last detail page. At a tab it does
    /// nothing beyond closing an empty search field.
    pub(super) fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        match main.visible(cx) {
            Visible::Detail(_) | Visible::OffTab(_) => self.on_nav(&Nav::Back, window, cx),
            Visible::Tab(_) if !main.search_open => {}
            Visible::Player(_) => {}
            Visible::Search | Visible::Tab(_) => {
                main.search_open = false;
                // raised over a result's page, it only goes back under it
                if !main.search_layer.lower() {
                    Self::clear_search(main, window, cx);
                }
                // a Play still being looked up from these results must not start now
                self.invalidate_navigation();
                // a focused result leaves with the results; keep the next Back reachable
                self.focus.focus(window, cx);
                if let Screen::Main(main) = &mut self.screen {
                    main.refresh_shown_if_stale(cx);
                }
                cx.notify();
            }
        }
    }

    /// Opens `view` as the detail page on top, subscribed to its Nav; a `kept` page
    /// stays reopenable after it closes.
    fn set_detail<V: Render + EventEmitter<Nav>>(
        &mut self,
        view: Entity<V>,
        page: Rc<dyn DetailPage>,
        placement: Placement,
        freshness: Freshness,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.invalidate_navigation();
        let nav = cx.subscribe_in(&view, window, |this, _, nav, window, cx| {
            this.on_nav(nav, window, cx)
        });
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        // Movie and Series pages go above Search and keep its query for the way back;
        // Settings and Watch stats replace a visible one
        if placement == Placement::OffTab && matches!(main.visible(cx), Visible::Search) {
            Self::clear_search(main, window, cx);
        }
        main.search_open = false;
        main.details
            .push(page, placement, freshness, window.focused(cx), vec![nav]);
        main.details.refresh_shown_if_stale(cx);
        cx.notify();
    }

    /// Opens `item`'s Movie or Series page, reusing a kept one.
    fn open_item<V: Render + EventEmitter<Nav>>(
        &mut self,
        item: &Item,
        new: impl FnOnce(Api, Item, &mut Context<V>) -> V,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) where
        Entity<V>: DetailPage,
    {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        let (view, freshness) = match main.details.reopen::<V>(&item.id, cx) {
            // push kept it current; without push it may have missed changes, and a
            // failed load has nothing to keep
            Some(view) if push_connected(cx) && !view.failed(cx) => (view, Freshness::loaded()),
            Some(view) => (view, Freshness::default()),
            None => {
                let (api, item) = (main.api.clone(), item.clone());
                (cx.new(|cx| new(api, item, cx)), Freshness::loaded())
            }
        };
        let page = Rc::new(view.clone());
        self.set_detail(view, page, Placement::UnderTab, freshness, window, cx);
    }

    fn open_series(&mut self, series: &Item, window: &mut Window, cx: &mut Context<Self>) {
        self.open_item(series, SeriesView::new, window, cx);
    }

    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // one Settings page at a time: an older one in history holds values from before,
        // and a change made there would write them all back
        if let Screen::Main(main) = &mut self.screen
            && let Some(at) = main.details.remove::<SettingsView>()
        {
            main.search_layer.removed(at);
        }
        let view = cx.new(|cx| SettingsView::new(&self.config, &self.mpv_conf, window, cx));
        let changed = cx.subscribe(&view, |this, _, SettingsChanged(new), cx| {
            this.apply_settings(new, cx)
        });
        let page = Rc::new(AnyView::from(view.clone()));
        self.set_detail(
            view,
            page,
            Placement::OffTab,
            Freshness::loaded(),
            window,
            cx,
        );
        if let Screen::Main(main) = &mut self.screen {
            main.details.hold(changed);
        }
    }

    pub(super) fn open_stats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        // one at a time, and asked afresh: the history has moved since an older one
        if let Some(at) = main.details.remove::<StatsPage>() {
            main.search_layer.removed(at);
        }
        let api = main.api.clone();
        let view = cx.new(|cx| StatsPage::new(api, cx));
        let page = Rc::new(AnyView::from(view.clone()));
        self.set_detail(
            view,
            page,
            Placement::OffTab,
            Freshness::loaded(),
            window,
            cx,
        );
    }

    fn open_movie(&mut self, movie: &Item, window: &mut Window, cx: &mut Context<Self>) {
        self.open_item(movie, MovieView::new, window, cx);
    }

    pub(super) fn focus_search(
        &mut self,
        _: &FocusSearch,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if matches!(&self.screen, Screen::Main(main) if main.player.is_none()) {
            self.invalidate_navigation();
        }
        if let Screen::Main(main) = &mut self.screen
            && main.player.is_none()
        {
            main.search_open = true;
            // brings a suspended search, query and results intact, to the top
            let has_query = main.searching(cx);
            main.search_layer.raise(main.details.len(), has_query);
            cx.notify();
            main.search_input
                .update(cx, |input, cx| input.focus(window, cx));
        }
    }
}

/// What a finished series Play lookup opens; `E` is the Next Up Episode.
enum SeriesPlay<E> {
    /// Its navigation context is gone, or a Player is already up.
    Ignore,
    Play(E),
    OpenSeries,
}

/// `lookup`: the navigation generation the lookup started in; any navigation, login or
/// logout since then moved `current` on. `player_open`: a slow lookup or a double click
/// lost to a Player that is already up.
fn series_play<E>(
    lookup: u64,
    current: u64,
    player_open: bool,
    next: anyhow::Result<Option<E>>,
) -> SeriesPlay<E> {
    if lookup != current || player_open {
        return SeriesPlay::Ignore;
    }
    match next {
        Ok(Some(episode)) => SeriesPlay::Play(episode),
        Ok(None) => SeriesPlay::OpenSeries,
        Err(err) => {
            crate::log::write(&format!("next up lookup failed: {err}"));
            SeriesPlay::OpenSeries
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SeriesPlay, series_play};

    fn episode() -> &'static str {
        "episode"
    }

    fn ignored(play: SeriesPlay<&str>) -> bool {
        matches!(play, SeriesPlay::Ignore)
    }

    #[test]
    fn a_current_lookup_plays_next_up_or_falls_back_to_the_series() {
        let play = series_play(3, 3, false, Ok(Some(episode())));
        assert!(matches!(play, SeriesPlay::Play("episode")));
        let none = series_play::<&str>(3, 3, false, Ok(None));
        assert!(matches!(none, SeriesPlay::OpenSeries));
        let failed = series_play::<&str>(3, 3, false, Err(anyhow::anyhow!("offline")));
        assert!(matches!(failed, SeriesPlay::OpenSeries));
    }

    #[test]
    fn a_lookup_resolving_after_navigation_or_a_new_session_does_nothing() {
        // navigating away, logging out and logging in each move the generation on
        for current in [4, 5, 6] {
            assert!(ignored(series_play(3, current, false, Ok(Some(episode())))));
            assert!(ignored(series_play(3, current, false, Ok(None))));
            let failed = series_play(3, current, false, Err(anyhow::anyhow!("401")));
            assert!(ignored(failed));
        }
    }

    #[test]
    fn a_competing_play_wins_over_an_older_lookup() {
        // a second Play moved the generation on, or already opened its Player
        assert!(ignored(series_play(3, 4, false, Ok(Some(episode())))));
        assert!(ignored(series_play(3, 3, true, Ok(Some(episode())))));
        assert!(ignored(series_play(3, 3, true, Ok(None))));
    }
}
