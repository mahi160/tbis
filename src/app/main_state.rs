//! The signed-in state: how `Main` is built, what is on screen, and keeping pages
//! current with the server.

use super::*;

/// A scan can push several updates in quick succession.
const PUSH_SETTLE: Duration = Duration::from_secs(2);
/// Pushed user data is patched in at once; which items a row holds is asked for again
/// this long after the first push of a burst.
const USER_DATA_SETTLE: Duration = Duration::from_millis(500);

impl Main {
    pub(super) fn searching(&self, cx: &App) -> bool {
        !self.search_input.read(cx).value().trim().is_empty()
    }

    /// What is on screen: the Player covers everything; Search covers the pages it was
    /// opened over, pages from its results cover it, and pages cover the tab.
    pub(super) fn visible(&self, cx: &App) -> Visible<'_> {
        if let Some((player, _)) = &self.player {
            Visible::Player(player)
        } else if self.search_shown(cx) {
            Visible::Search
        } else if let Some(view) = self.details.shown() {
            match self.details.placement() {
                Some(Placement::OffTab) => Visible::OffTab(view),
                _ => Visible::Detail(view),
            }
        } else {
            Visible::Tab(self.tab)
        }
    }

    /// Whether Search is what the pages show: not suspended under a page opened from
    /// its results, and with a query or (focused and empty) recent searches.
    pub(super) fn search_shown(&self, cx: &App) -> bool {
        self.details.len() <= self.search_layer.depth
            && (self.searching(cx) || (self.search_open && self.search.read(cx).has_recent()))
    }

    fn tab_visible(&self, tab: Tab, cx: &App) -> bool {
        self.tab == tab && self.tab_on_screen(cx)
    }

    fn tab_on_screen(&self, cx: &App) -> bool {
        self.details.is_empty() && self.player.is_none() && !self.search_shown(cx)
    }

    fn mark_tabs_stale(&self, cx: &mut App) {
        self.home.update(cx, |view, _| view.mark_stale());
        self.movies.update(cx, |view, _| view.mark_stale());
        self.series.update(cx, |view, _| view.mark_stale());
    }

    fn mark_all_stale(&mut self, cx: &mut App) {
        self.mark_tabs_stale(cx);
        self.search.update(cx, |view, _| view.mark_stale());
        self.details.mark_stale();
    }

    /// Tab visit: reloads the tab only when its data is stale.
    pub(super) fn refresh_tab_if_stale(&self, cx: &mut App) {
        match self.tab {
            Tab::Movies => self.movies.update(cx, |view, cx| view.refresh_if_stale(cx)),
            Tab::Series => self.series.update(cx, |view, cx| view.refresh_if_stale(cx)),
            Tab::Home => self.home.update(cx, |view, cx| view.refresh_if_stale(cx)),
        }
    }

    /// Back to a page after a detail page or the Player. Without push, anything may
    /// have changed meanwhile, so every page counts as stale.
    pub(super) fn refresh_after_leaving(&mut self, cx: &mut App) {
        if !push_connected(cx) {
            self.mark_all_stale(cx);
        }
        self.refresh_shown_if_stale(cx);
    }

    /// Reloads the page on screen when its data is stale.
    pub(super) fn refresh_shown_if_stale(&mut self, cx: &mut App) {
        if self.player.is_some() {
            return;
        }
        if self.search_shown(cx) {
            self.search.update(cx, |view, cx| view.refresh_if_stale(cx));
        } else if !self.details.refresh_shown_if_stale(cx) {
            self.refresh_tab_if_stale(cx);
        }
    }

    fn apply_user_data(&self, changes: &[UserDataChange], cx: &mut App) {
        let movies = self.tab_visible(Tab::Movies, cx);
        self.home.update(cx, |view, cx| {
            view.apply_user_data(changes, cx);
            view.mark_stale();
        });
        self.movies
            .update(cx, |view, cx| view.apply_user_data(changes, movies, cx));
        // marked stale, not reloaded: that waits for the burst to settle
        self.series
            .update(cx, |view, cx| view.apply_user_data(changes, false, cx));
        self.search
            .update(cx, |view, cx| view.apply_user_data(changes, cx));
        let ids: Vec<_> = changes
            .iter()
            .map(|change| change.item_id.clone())
            .collect();
        self.details.reload_mentioning(&ids, cx);
    }

    fn apply_library_change(&self, change: &LibraryChange, cx: &mut App) {
        self.mark_tabs_stale(cx);
        self.search.update(cx, |view, _| view.mark_stale());
        self.details.reload_mentioning(&change.ids, cx);
    }

    /// After (re)connecting push: changes may have been missed, so nothing is trusted.
    fn resync(&mut self, cx: &mut App) {
        self._library_reload = Task::ready(());
        self.details.resync();
        self.mark_all_stale(cx);
        self.refresh_shown_if_stale(cx);
    }

    /// Points the page backdrop at the current tab's pool; nothing loads while `on` is false.
    pub(super) fn sync_backdrops(&self, on: bool, cx: &mut App) {
        if !on {
            return;
        }
        let kind = match self.tab {
            Tab::Home => None,
            Tab::Movies => Some(Kind::Movie),
            Tab::Series => Some(Kind::Series),
        };
        self.backdrops
            .update(cx, |backdrops, cx| backdrops.show(kind, cx));
    }
}

impl AppView {
    pub(super) fn main_screen(
        session: Session,
        config: &Config,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Screen {
        let (expired_tx, mut expired_rx) = futures::channel::mpsc::unbounded();
        let server = session.server.clone();
        let api = Api::new(
            cx.http_client(),
            session.clone(),
            server,
            config.device_id.clone(),
            expired_tx,
        );
        let (events_tx, mut events_rx) = futures::channel::mpsc::unbounded();
        let _socket = jellyfin::listen(&api, events_tx);
        let _server_events = cx.spawn(async move |this, cx| {
            while let Some(event) = futures::StreamExt::next(&mut events_rx).await {
                if this
                    .update(cx, |this, cx| this.on_server_event(event, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let _expired = cx.spawn_in(window, async move |this, cx| {
            if futures::StreamExt::next(&mut expired_rx).await.is_some() {
                this.update_in(cx, |this, window, cx| this.session_expired(window, cx))
                    .ok();
            }
        });
        let reports = Reporter::new(api.clone(), cx);
        let home = cx.new(|cx| {
            let mut home = HomeView::new(api.clone(), config.settings.home_layout, cx);
            home.refresh(cx);
            home
        });
        let grouping = config.settings.library_grouping;
        let movies = cx
            .new(|cx| LibraryView::new(Kind::Movie, api.clone(), config.movies_sort, grouping, cx));
        let series = cx.new(|cx| {
            LibraryView::new(Kind::Series, api.clone(), config.series_sort, grouping, cx)
        });
        let local = [movies.clone(), series.clone()];
        let recent = config.recent_searches.clone();
        let search = cx.new(|cx| SearchView::new(api.clone(), local, recent, cx));
        let recent_focus = search.read(cx).recent_focus().clone();
        let search_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search")
                .clean_on_escape()
        });
        let backdrops = cx.new(|cx| Backdrops::new(api.clone(), cx));
        let _subscriptions = [
            cx.subscribe_in(&movies, window, |this, _, SortChanged(sort), _, _| {
                this.config.movies_sort = *sort;
                this.save_preferences("sort");
            }),
            cx.subscribe_in(&series, window, |this, _, SortChanged(sort), _, _| {
                this.config.series_sort = *sort;
                this.save_preferences("sort");
            }),
            cx.subscribe_in(&home, window, |this, _, nav, window, cx| {
                this.on_nav(nav, window, cx)
            }),
            cx.subscribe_in(&movies, window, |this, _, nav, window, cx| {
                this.on_nav(nav, window, cx)
            }),
            cx.subscribe_in(&series, window, |this, _, nav, window, cx| {
                this.on_nav(nav, window, cx)
            }),
            cx.subscribe_in(&search, window, |this, search, nav, window, cx| {
                // opening a result is what makes a query worth keeping
                search.update(cx, |search, cx| search.remember(cx));
                this.on_nav(nav, window, cx)
            }),
            cx.subscribe_in(&search, window, Self::on_search_event),
            cx.subscribe_in(&search_input, window, Self::on_search_input),
            cx.on_focus_out(&recent_focus, window, Self::on_recent_focus_out),
        ];
        let main = Main {
            session,
            api,
            reports,
            tab: Tab::Home,
            home,
            movies,
            series,
            search_input,
            search,
            backdrops,
            search_open: false,
            search_layer: SearchLayer::default(),
            details: Details::default(),
            _socket,
            _server_events,
            _library_reload: Task::ready(()),
            _user_data_reload: None,
            player: None,
            player_return: None,
            _subscriptions,
            _expired,
        };
        cx.set_global(Push(false));
        main.sync_backdrops(config.settings.backdrops.0, cx);
        Screen::Main(main)
    }

    pub(super) fn on_server_event(&mut self, event: ServerEvent, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        match event {
            ServerEvent::Connected => {
                cx.set_global(Push(true));
                // HTTP may have loaded pages before even the first handshake.
                main.resync(cx);
            }
            ServerEvent::Disconnected => cx.set_global(Push(false)),
            ServerEvent::UserDataChanged(changes) => {
                main.apply_user_data(&changes, cx);
                // not restarted by later pushes, which could put it off for ever
                if main._user_data_reload.is_none() {
                    main._user_data_reload = Some(cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(USER_DATA_SETTLE).await;
                        this.update(cx, |this, cx| {
                            if let Screen::Main(main) = &mut this.screen {
                                main._user_data_reload = None;
                                if main.tab_on_screen(cx) || main.search_shown(cx) {
                                    main.refresh_shown_if_stale(cx);
                                }
                            }
                        })
                        .ok();
                    }));
                }
            }
            ServerEvent::LibraryChanged(change) => {
                main.apply_library_change(&change, cx);
                main._library_reload = cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(PUSH_SETTLE).await;
                    this.update(cx, |this, cx| {
                        if let Screen::Main(main) = &mut this.screen
                            && (main.tab_on_screen(cx) || main.search_shown(cx))
                        {
                            main.refresh_shown_if_stale(cx);
                        }
                    })
                    .ok();
                });
            }
        }
    }
}
