use std::rc::Rc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::component::{Root, WindowExt as _};
use gpui_kit::*;

use crate::artwork;
use crate::backdrops::Backdrops;
use crate::components::dialog::unsaved_mpv_dialog;
use crate::components::image_cache::{LruImages, cached_images};
use crate::components::layout::{grow, screen};
use crate::components::status::error_banner;
use crate::config::{self, Config, WindowState};
use crate::design;
use crate::freshness::{Freshness, Push, push_connected};
use crate::home::HomeView;
use crate::jellyfin::{self, Api, Item, Kind, LibraryChange, ServerEvent, Session, UserDataChange};
use crate::library::{LibraryView, SortChanged};
use crate::login::{LoggedIn, LoginView};
use crate::movie::MovieView;
use crate::nav::Nav;
use crate::player::{Closed, PlayerView, Reporter};
use crate::search::{SearchEvent, SearchView};
use crate::series::SeriesView;
use crate::settings::{MpvConfigDraft, Settings, SettingsChanged, SettingsView};
use crate::shortcuts::{self, ShowShortcuts};
use crate::stats::StatsPage;
use crate::support_dir;
use crate::theme;
use details::{DetailPage, Details, Placement};
mod details;
mod search_focus;
mod title_bar;
mod updates;

use search_focus::SearchLayer;

actions!(
    tbis,
    [FocusSearch, GoBack, ShowHome, ShowMovies, ShowSeries]
);

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Home,
    Movies,
    Series,
}

const TABS: [(Tab, &str); 3] = [
    (Tab::Home, "Home"),
    (Tab::Movies, "Movies"),
    (Tab::Series, "Series"),
];

/// A scan can push several updates in quick succession.
const PUSH_SETTLE: Duration = Duration::from_secs(2);

struct Main {
    session: Session,
    api: Api,
    /// The one playback report queue; outlives each Player so quit can wait on it.
    reports: Reporter,
    tab: Tab,
    home: Entity<HomeView>,
    movies: Entity<LibraryView>,
    series: Entity<LibraryView>,
    search_input: Entity<InputState>,
    search: Entity<SearchView>,
    /// Library backdrop behind Home, Movies and Series (Settings > Backdrops).
    backdrops: Entity<Backdrops>,
    /// Search input expanded in title bar; collapses to an icon on blur.
    search_open: bool,
    search_layer: SearchLayer,
    details: Details,
    _socket: jellyfin::Listener,
    _server_events: Task<()>,
    _library_reload: Task<()>,
    player: Option<(Entity<PlayerView>, Subscription)>,
    /// What had the keyboard when the Player opened; it gets it back.
    player_return: Option<FocusHandle>,
    _subscriptions: [Subscription; 9],
    /// Waits for `Api`'s 401 signal; dropped with Main so a stale one can't fire later.
    _expired: Task<()>,
}

/// The topmost destination of the signed-in app. `Player`, `Search` and `OffTab` belong
/// to no tab; `Detail` and `Tab` belong to the current one.
enum Visible<'a> {
    Player(&'a Entity<PlayerView>),
    Search,
    OffTab(AnyView),
    Detail(AnyView),
    Tab(Tab),
}

impl AppView {
    fn allow_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.confirming_quit {
            return false;
        }
        if self.mpv_conf.update(cx, MpvConfigDraft::flush) {
            return true;
        }

        self.confirming_quit = true;
        window.activate_window();
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (discard, close) = (this.clone(), this.clone());
            unsaved_mpv_dialog(
                alert,
                Box::new(move |_, _, cx| {
                    discard
                        .update(cx, |this, cx| {
                            this.mpv_conf.update(cx, MpvConfigDraft::clear_pending);
                            cx.quit();
                        })
                        .ok();
                }),
                Box::new(move |_, _, cx| {
                    close
                        .update(cx, |this, _| this.confirming_quit = false)
                        .ok();
                }),
                cx,
            )
        });
        false
    }

    /// Saves volume/track prefs, finalizes an open Player's load and returns the wait
    /// for every queued playback report, including ones from an earlier close. Called
    /// from both quit paths (see the two `on_app_quit`/`on_window_should_close`
    /// registrations in `new`) since either one may run while the other silently no-ops.
    fn prepare_quit(&mut self, cx: &mut Context<Self>) -> Option<impl Future<Output = ()> + use<>> {
        let mut reports = None;
        if let Screen::Main(main) = &self.screen {
            if let Some((player, _)) = &main.player {
                let (volume, muted) = player.read(cx).volume_state();
                self.config.volume = volume;
                self.config.muted = muted;
                self.config.set_track_prefs(player.read(cx).track_prefs());
                player.update(cx, |player, _| player.end_for_quit());
            }
            reports = Some(main.reports.flush());
        }
        // waited for: the process is about to go. A failure is logged by the writer.
        drop(self.writer.save_now(&self.config, "volume/window"));
        reports
    }
}

impl Main {
    fn searching(&self, cx: &App) -> bool {
        !self.search_input.read(cx).value().trim().is_empty()
    }

    /// What is on screen: the Player covers everything; Search covers the pages it was
    /// opened over, pages from its results cover it, and pages cover the tab.
    fn visible(&self, cx: &App) -> Visible<'_> {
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
    fn search_shown(&self, cx: &App) -> bool {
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
    fn refresh_tab_if_stale(&self, cx: &mut App) {
        match self.tab {
            Tab::Movies => self.movies.update(cx, |view, cx| view.refresh_if_stale(cx)),
            Tab::Series => self.series.update(cx, |view, cx| view.refresh_if_stale(cx)),
            Tab::Home => self.home.update(cx, |view, cx| view.refresh_if_stale(cx)),
        }
    }

    /// Back to a page after a detail page or the Player. Without push, anything may
    /// have changed meanwhile, so every page counts as stale.
    fn refresh_after_leaving(&mut self, cx: &mut App) {
        if !push_connected(cx) {
            self.mark_all_stale(cx);
        }
        self.refresh_shown_if_stale(cx);
    }

    /// Reloads the page on screen when its data is stale.
    fn refresh_shown_if_stale(&mut self, cx: &mut App) {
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
        let home = self.tab_visible(Tab::Home, cx);
        let movies = self.tab_visible(Tab::Movies, cx);
        let series = self.tab_visible(Tab::Series, cx);
        self.home.update(cx, |view, cx| {
            view.apply_user_data(changes, cx);
            view.mark_stale();
            if home {
                view.refresh(cx);
            }
        });
        self.movies
            .update(cx, |view, cx| view.apply_user_data(changes, movies, cx));
        self.series
            .update(cx, |view, cx| view.apply_user_data(changes, series, cx));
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
    fn sync_backdrops(&self, on: bool, cx: &mut App) {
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

#[allow(clippy::large_enum_variant)] // one instance
enum Screen {
    Login {
        view: Entity<LoginView>,
        _subscription: Subscription,
    },
    Main(Main),
}

/// Decoded images kept for every page together: about 185 posters.
const DECODED_BYTES: usize = 128 << 20;

pub struct AppView {
    config: Config,
    images: Entity<LruImages>,
    /// Show one notification per streak of failed preference saves.
    preference_save_failed: bool,
    /// Every configuration write goes through it, in order.
    writer: config::Writer,
    _save_results: Task<()>,
    screen: Screen,
    mpv_conf: Entity<MpvConfigDraft>,
    _mpv_conf_observer: Subscription,
    confirming_quit: bool,
    /// Keeps app-wide shortcuts (⌘F) reachable when nothing else has focus.
    focus: FocusHandle,
    /// Tracks size/position into `config.window`; saved with the rest on quit.
    _window_bounds: Subscription,
    /// Picks up a change to the system's reduced-motion switch.
    _window_activation: Subscription,
    /// Update check or install in flight; replacing it cancels the old one.
    _update: Task<()>,
    /// Cancels pending series Play lookups when their navigation context changes.
    navigation_generation: u64,
    navigation_lookup: Task<()>,
}

impl AppView {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if let Some(err) = config::load_error(&config) {
            let message = format!(
                "Could not load saved configuration ({err}). It was not overwritten; fix or move config.json to recover."
            );
            // notifications live in the window's root, which wraps this view only once built
            cx.defer_in(window, move |_, window, cx| {
                window.push_notification(Notification::error(message), cx);
            });
        }
        Settings::from_config(&config).set_globals(None, cx);
        let screen = match config.session.clone() {
            Some(session) => Self::main_screen(session, &config, window, cx),
            None => Self::login_screen(&config, window, cx),
        };
        let focus = cx.focus_handle();
        if matches!(screen, Screen::Main(_)) {
            focus.focus(window, cx);
        }
        let mpv_conf = cx.new(|_| MpvConfigDraft::default());
        let _mpv_conf_observer = cx.observe(&mpv_conf, |_, _, cx| cx.notify());
        let main_window = window.window_handle();
        let weak = cx.weak_entity();
        let request_quit = move |cx: &mut App| {
            let weak = weak.clone();
            // The window may still be borrowed by the key dispatch, including from PiP.
            cx.defer(move |cx| {
                main_window
                    .update(cx, |_, window, cx| {
                        if weak
                            .update(cx, |this, cx| this.allow_quit(window, cx))
                            .unwrap_or(false)
                        {
                            cx.quit();
                        }
                    })
                    .ok();
            });
        };
        let request_close = request_quit.clone();
        // `App`'s global handlers, not `Context::on_action`, which shadows it
        App::on_action(cx, move |_: &crate::Quit, cx| request_quit(cx));
        // PiP consumes CloseWindow itself before it reaches the global handler.
        App::on_action(cx, move |_: &crate::CloseWindow, cx| request_close(cx));

        // cmd-Q: entity's still alive when this runs (shutdown() awaits quit_observers
        // before dropping windows), so the weak-entity update below succeeds directly.
        cx.on_app_quit(|this, cx| {
            // Best effort for OS shutdown paths that cannot be interrupted here.
            this.mpv_conf.update(cx, MpvConfigDraft::flush);
            let report = this.prepare_quit(cx);
            async move {
                if let Some(report) = report {
                    report.await;
                }
            }
        })
        .detach();
        // Window close (red button): the window (and this view) is torn down *before*
        // `on_app_quit` runs, so the callback above silently no-ops there. Snapshot the
        // report now, while still alive, and hand it to a plain, entity-free `on_app_quit`
        // so it still gets the shutdown budget regardless of teardown order.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            if !weak
                .update(cx, |this, cx| this.allow_quit(window, cx))
                .unwrap_or(true)
            {
                return false;
            }
            if let Some(report) = weak
                .update(cx, |this, cx| this.prepare_quit(cx))
                .ok()
                .flatten()
            {
                let mut report = Some(report);
                cx.on_app_quit(move |_cx| {
                    let report = report.take();
                    async move {
                        if let Some(report) = report {
                            report.await;
                        }
                    }
                })
                .detach();
            }
            true
        });
        // A control that had focus can stop being drawn (a menu hands focus back to the
        // closed search; Retry goes away with its error), leaving app shortcuts dead.
        cx.on_focus_lost(window, |this, window, cx| {
            let Screen::Main(main) = &this.screen else {
                return;
            };
            match &main.player {
                // e.g. the Up Next card left with its focused button
                Some((player, _)) => {
                    let player = player.clone();
                    player.update(cx, |player, cx| player.refocus(window, cx));
                }
                None => this.focus.focus(window, cx),
            }
        })
        .detach();
        let (writer, mut saved) = config::Writer::new();
        let _save_results = cx.spawn_in(window, async move |this, cx| {
            while let Some(result) = saved.next().await {
                if this
                    .update_in(cx, |this, window, cx| {
                        this.preferences_saved(result, window, cx)
                    })
                    .is_err()
                {
                    break;
                }
            }
        });
        let _window_bounds = cx.observe_window_bounds(window, |this, window, _| {
            this.config.window = Some(WindowState::from(window.window_bounds()));
        });
        // macOS and Windows are read only when asked, and the switch is flipped elsewhere
        let _window_activation = cx.observe_window_activation(window, |_, window, cx| {
            if window.is_window_active() {
                gpui_kit::base::apply_system_reduce_motion(cx);
            }
        });
        let mut this = Self {
            config,
            images: cx.new(|cx| LruImages::new(DECODED_BYTES, cx)),
            preference_save_failed: false,
            writer,
            _save_results,
            screen,
            mpv_conf,
            _mpv_conf_observer,
            confirming_quit: false,
            focus,
            _window_bounds,
            _window_activation,
            _update: Task::ready(()),
            navigation_generation: 0,
            navigation_lookup: Task::ready(()),
        };
        this.check_for_updates(false, window, cx);
        this
    }

    fn login_screen(config: &Config, window: &mut Window, cx: &mut Context<Self>) -> Screen {
        let login = cx.new(|cx| LoginView::new(config.device_id.clone(), window, cx));
        let subscription =
            cx.subscribe_in(&login, window, |this, _, LoggedIn(session), window, cx| {
                this.invalidate_navigation();
                this.config.session = Some(session.clone());
                drop(this.writer.save_now(&this.config, "session"));
                this.screen = Self::main_screen(session.clone(), &this.config, window, cx);
                this.focus.focus(window, cx);
                cx.notify();
            });
        Screen::Login {
            view: login,
            _subscription: subscription,
        }
    }

    fn main_screen(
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
            let mut home = HomeView::new(api.clone(), config.home_layout, cx);
            home.refresh(cx);
            home
        });
        let grouping = config.library_grouping;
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
            player: None,
            player_return: None,
            _subscriptions,
            _expired,
        };
        cx.set_global(Push(false));
        main.sync_backdrops(config.backdrops.0, cx);
        Screen::Main(main)
    }

    fn on_server_event(&mut self, event: ServerEvent, cx: &mut Context<Self>) {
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
            ServerEvent::UserDataChanged(changes) => main.apply_user_data(&changes, cx),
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

    fn invalidate_navigation(&mut self) {
        self.navigation_generation = self.navigation_generation.wrapping_add(1);
        self.navigation_lookup = Task::ready(());
    }

    fn select_tab(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_navigation();
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        main.tab = TABS[index].0;
        main.sync_backdrops(self.config.backdrops.0, cx);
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
    fn on_nav(&mut self, nav: &Nav, window: &mut Window, cx: &mut Context<Self>) {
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
    fn go_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            // push kept it current; without push it may have missed changes
            Some(view) if push_connected(cx) => (view, Freshness::loaded()),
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

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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

    fn open_stats(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &self.screen else {
            return;
        };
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

    fn focus_search(&mut self, _: &FocusSearch, window: &mut Window, cx: &mut Context<Self>) {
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

    fn open_player(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        let (api, reports) = (main.api.clone(), main.reports.clone());
        // before the Player takes it
        main.player_return = window.focused(cx);
        let config = &self.config;
        let player = cx.new(|cx| PlayerView::new(api, reports, item, config, window, cx));
        let subscription =
            cx.subscribe_in(&player, window, |this, _, closed: &Closed, window, cx| {
                this.config.volume = closed.volume;
                this.config.muted = closed.muted;
                this.config.set_track_prefs(closed.track_prefs.clone());
                this.save_preferences("volume/track preferences");
                this.close_player(window, cx)
            });
        main.player = Some((player, subscription));
        set_video_background(true, window, cx);
        cx.notify();
    }

    fn close_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        main.player = None; // drops mpv
        set_video_background(false, window, cx);
        main.refresh_after_leaving(cx);
        self.focus.focus(window, cx);
        if let Some(focus) = main.player_return.take() {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Server rejected the token: leave the Player (keeping its volume/tracks), then
    /// sign in again with the server prefilled. The reports the teardown queues are
    /// rejected too; this session's expiry receiver has had its one signal, so they
    /// can't sign out again.
    fn session_expired(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &self.screen else {
            return;
        };
        let server = main.session.server.clone();
        if let Some((player, _)) = &main.player {
            player.update(cx, |player, cx| player.tear_down(cx));
            let player = player.read(cx);
            (self.config.volume, self.config.muted) = player.volume_state();
            self.config.set_track_prefs(player.track_prefs());
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            set_video_background(false, window, cx);
        }
        self.log_out(window, cx);
        if let Screen::Login { view, .. } = &self.screen {
            view.update(cx, |login, cx| login.expired(&server, window, cx));
        }
    }

    /// Puts a changed Settings into the running app and saves it: each effect only when
    /// its value changed.
    fn apply_settings(&mut self, new: &Settings, cx: &mut Context<Self>) {
        let old = Settings::from_config(&self.config);
        new.write_to(&mut self.config);
        new.set_globals(Some(&old), cx);
        if new.theme != old.theme || new.custom_theme != old.custom_theme {
            theme::apply(&new.theme, new.custom_theme.as_deref(), cx);
        }
        if let Screen::Main(main) = &self.screen {
            if new.backdrops != old.backdrops {
                main.sync_backdrops(new.backdrops.0, cx);
            }
            if new.home_layout != old.home_layout {
                main.home
                    .update(cx, |view, cx| view.set_layout(new.home_layout, cx));
            }
            if new.library_grouping != old.library_grouping {
                for view in [&main.movies, &main.series] {
                    view.update(cx, |view, cx| view.set_grouping(new.library_grouping, cx));
                }
            }
        }
        self.save_preferences("settings");
    }

    /// Saves off the UI thread; `preferences_saved` hears how it went.
    fn save_preferences(&self, what: &'static str) {
        self.writer.save(&self.config, what);
    }

    /// Says once that preferences aren't reaching disk, until a save works again.
    fn preferences_saved(&mut self, result: config::Saved, window: &mut Window, cx: &mut App) {
        if result.is_ok() {
            self.preference_save_failed = false;
        } else if !self.preference_save_failed {
            self.preference_save_failed = true;
            window.push_notification(
                Notification::error("Couldn't save preferences. Changes may not survive restart."),
                cx,
            );
        }
    }

    fn log_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_navigation();
        let persistence = self.writer.forget_session(&mut self.config);
        self.images
            .update(cx, |images, cx| images.clear(Some(window), cx));
        artwork::clear(&support_dir::artwork_dir());
        self.screen = Self::login_screen(&self.config, window, cx);
        if let Err(message) = persistence {
            window.push_notification(Notification::error(message), cx);
        }
        cx.notify();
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

/// Player needs the window see-through so mpv's layer below gpui shows (ADR-0001).
fn set_video_background(video: bool, window: &mut Window, cx: &mut App) {
    window.set_background_appearance(if video {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Opaque
    });
    if let Some(Some(root)) = window.root::<Root>() {
        root.update(cx, |root, cx| {
            root.style().background = video.then(|| design::overlay::CLEAR.into());
            cx.notify();
        });
    }
}

/// Fixed-width digits app-wide, so timecodes and counters don't jitter as they tick.
fn tabular_figures() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = self.render_screen(cx);
        cached_images(&self.images, screen).size_full()
    }
}

impl AppView {
    fn render_screen(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (content, backdrop) = match &self.screen {
            Screen::Login { view, .. } => (view.clone().into_any_element(), None),
            Screen::Main(main) => {
                let visible = main.visible(cx);
                let home_shown = matches!(visible, Visible::Tab(Tab::Home));
                main.home.update(cx, |home, _| home.set_shown(home_shown));
                // only a tab page sits on the Library backdrop
                let backdrop = (self.config.backdrops.0 && matches!(visible, Visible::Tab(_)))
                    .then(|| main.backdrops.clone());
                let content = match visible {
                    // the Player takes the whole window: no title bar or banners
                    Visible::Player(player) => {
                        return div()
                            .size_full()
                            .font_features(tabular_figures())
                            .on_action(|_: &ShowShortcuts, window, cx| shortcuts::open(window, cx))
                            .child(player.clone())
                            .into_any_element();
                    }
                    Visible::Search => main.search.clone().into_any_element(),
                    Visible::OffTab(view) | Visible::Detail(view) => view.into_any_element(),
                    Visible::Tab(Tab::Home) => main.home.clone().into_any_element(),
                    Visible::Tab(Tab::Movies) => main.movies.clone().into_any_element(),
                    Visible::Tab(Tab::Series) => main.series.clone().into_any_element(),
                };
                (content, backdrop)
            }
        };

        let warning = self.mpv_conf.read(cx).error().map(|error| {
            let draft = self.mpv_conf.clone();
            error_banner(
                error,
                Box::new(move |_, _, cx| {
                    draft.update(cx, MpvConfigDraft::retry);
                }),
                false,
                cx,
            )
            .px(design::page())
        });
        screen(cx)
            .font_features(tabular_figures())
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go_back(window, cx)))
            .on_action(cx.listener(|this, _: &ShowHome, window, cx| this.select_tab(0, window, cx)))
            .on_action(
                cx.listener(|this, _: &ShowMovies, window, cx| this.select_tab(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowSeries, window, cx| this.select_tab(2, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.go_back(window, cx)),
            )
            .on_action(|_: &ShowShortcuts, window, cx| shortcuts::open(window, cx))
            .child(self.render_title_bar(cx))
            .children(warning)
            .child(grow().relative().children(backdrop).child(content))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::{AppView, SeriesPlay, series_play};
    use gpui_kit::component::{Root, WindowExt as _};
    use gpui_kit::{AppContext as _, TestAppContext};

    #[gpui_kit::test]
    fn a_config_that_will_not_load_opens_the_app_and_says_so(cx: &mut TestAppContext) {
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(config, window, cx));
            Root::new(view, window, cx)
        });
        cx.run_until_parked();

        let shown = cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(shown, 1);
    }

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
