use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::notification::Notification;
use gpui_kit::*;

use crate::artwork;
use crate::backdrops::Backdrops;
use crate::components::image_cache::LruImages;
use crate::config::{self, Config, WindowState};
use crate::freshness::{Freshness, Push, push_connected};
use crate::home::HomeView;
use crate::jellyfin::{self, Api, Item, Kind, LibraryChange, ServerEvent, Session, UserDataChange};
use crate::library::{LibraryView, SortChanged};
use crate::login::{LoggedIn, LoginView};
use crate::nav::Nav;
use crate::player::{PlayerView, Reporter};
use crate::search::{SearchEvent, SearchView};
use crate::settings::{MpvConfigDraft, SettingsChanged, SettingsView};
use crate::shortcuts;
use crate::support_dir;
use crate::user_data;
use details::{DetailPage, Details, Placement};
mod details;
mod main_state;
mod navigation;
mod player;
mod preferences;
mod quit;
mod render;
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
    _user_data_reload: Option<Task<()>>,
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
    /// Waiting for the last playback reports before quitting.
    quitting: bool,
    /// Keeps app-wide shortcuts (⌘F) reachable when nothing else has focus.
    focus: FocusHandle,
    /// The page under the title bar: where focus goes when its holder stops being drawn,
    /// so that Tab carries on in the page.
    page_focus: FocusHandle,
    /// Tracks size/position into `config.window`; saved with the rest on quit.
    _window_bounds: Subscription,
    /// Picks up a change to the system's reduced-motion switch.
    _window_activation: Subscription,
    /// Update check or install in flight; replacing it cancels the old one.
    _update: Task<()>,
    install: updates::Install,
    /// Cancels pending series Play lookups when their navigation context changes.
    navigation_generation: u64,
    navigation_lookup: Task<()>,
}

impl AppView {
    pub fn new(config: Config, window: &mut Window, cx: &mut Context<Self>) -> Self {
        if let Some(message) = config::load_error(&config) {
            let message = message.to_string();
            // notifications live in the window's root, which wraps this view only once built
            cx.defer_in(window, move |_, window, cx| {
                window.push_notification(Notification::error(message), cx);
            });
        }
        config.settings.set_globals(None, cx);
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
        Self::register_quit(window, cx);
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
                None => this.page_focus.focus(window, cx),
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
            quitting: false,
            focus,
            page_focus: cx.focus_handle(),
            _window_bounds,
            _window_activation,
            _update: Task::ready(()),
            install: Default::default(),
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
                let saved = this.writer.barrier(&this.config, "session");
                let token = session.token.clone();
                this.when_saved(saved, window, cx, move |this, err, window, cx| {
                    // signed out again meanwhile, so there is no sign-in to lose
                    if this.config.session.as_ref().is_none_or(|s| s.token != token) {
                        return;
                    }
                    // the later ordinary saves would only repeat this
                    this.preference_save_failed = true;
                    // the kind only: an error can quote the configuration
                    let message = format!(
                        "Couldn't save your sign-in ({}). You may have to sign in again after a restart.",
                        err.kind()
                    );
                    window.push_notification(Notification::error(message), cx);
                });
                this.screen = Self::main_screen(session.clone(), &this.config, window, cx);
                this.focus.focus(window, cx);
                cx.notify();
            });
        Screen::Login {
            view: login,
            _subscription: subscription,
        }
    }

    /// Log out from the menu: also ends the token on the server. An expired session
    /// goes straight to `log_out`, its token already rejected.
    fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Screen::Main(main) = &self.screen {
            let (api, reports) = (main.api.clone(), main.reports.flush());
            let sent = after_toggles(reports, cx);
            revoke(api, sent, cx);
        }
        self.log_out(window, cx);
    }

    fn log_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_navigation();
        // the next account's toggles don't queue behind this one's
        drop(user_data::take_pending(cx));
        // signed out in memory already; the disk is waited for without holding the UI
        let saved = self.writer.forget_session(&mut self.config);
        self.when_saved(saved, window, cx, |_, err, window, cx| {
            let message = config::logout_failed(&err);
            window.push_notification(Notification::error(message), cx);
        });
        self.images
            .update(cx, |images, cx| images.clear(Some(window), cx));
        artwork::clear(&support_dir::artwork_dir());
        self.screen = Self::login_screen(&self.config, window, cx);
        cx.notify();
    }

    /// Calls `failed` should the write `saved` waits on fail or take too long.
    fn when_saved(
        &self,
        saved: impl Future<Output = std::io::Result<()>> + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
        failed: impl FnOnce(&mut Self, std::io::Error, &mut Window, &mut Context<Self>) + 'static,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let timeout = cx.background_executor().timer(config::BARRIER);
            if let Err(err) = config::within(saved, timeout).await {
                this.update_in(cx, |this, window, cx| failed(this, err, window, cx))
                    .ok();
            }
        })
        .detach();
    }
}

/// How long signing out waits for watched and favorite changes still being sent.
const TOGGLE_DRAIN: Duration = Duration::from_secs(10);

/// `reports`, then the toggles asked for before now: both still need the token. A server
/// that answers neither holds up only the toggles' share, and not for ever.
fn after_toggles(
    reports: impl Future<Output = ()> + 'static,
    cx: &mut App,
) -> impl Future<Output = ()> + 'static {
    let toggles = user_data::take_pending(cx);
    let executor = cx.background_executor().clone();
    async move {
        reports.await;
        let deadline = executor.timer(TOGGLE_DRAIN);
        futures::future::select(std::pin::pin!(toggles), deadline).await;
    }
}

/// Ends `api`'s token on the server once `reports` are sent: the last one, which saves
/// the position, still needs it. Best effort; the local log out never waits for it.
fn revoke(api: Api, reports: impl Future<Output = ()> + 'static, cx: &mut App) {
    cx.spawn(async move |_| {
        reports.await;
        if let Err(err) = api.log_out().await {
            crate::log::write(&format!("server log out failed: {err}"));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use futures::channel::oneshot;
    use gpui_kit::component::{Root, WindowExt as _};
    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, TestAppContext};

    use std::time::Duration;

    use super::updates::Install;
    use super::{Api, AppView, Item, LoggedIn, Screen, Session, after_toggles, revoke};
    use crate::components::toggle_button::Toggle;
    use crate::config::{self, Config};
    use crate::jellyfin::ServerEvent;
    use crate::series::SeriesView;
    use crate::user_data::toggle;

    #[gpui_kit::test]
    fn log_out_ends_the_token_only_after_the_queued_reports(cx: &mut TestAppContext) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let http = FakeHttpClient::create(move |request| {
            let token_sent = request.headers()["Authorization"]
                .to_str()
                .is_ok_and(|auth| auth.contains("tok"));
            seen.lock().unwrap().push(format!(
                "{} {} {token_sent}",
                request.method(),
                request.uri().path()
            ));
            async { Ok(Response::builder().status(204).body(AsyncBody::empty())?) }
        });
        let session = Session {
            server: "http://jellyfin.test".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        let (expired, _) = futures::channel::mpsc::unbounded();
        let server = session.server.clone();
        let api = Api::new(http, session, server, "device".into(), expired);

        let (sent, reports) = oneshot::channel::<()>();
        cx.update(|cx| {
            let reports = async move {
                let _ = reports.await;
            };
            revoke(api, reports, cx);
        });
        cx.run_until_parked();
        assert!(asked.lock().unwrap().is_empty(), "a report still needs it");

        sent.send(()).unwrap();
        cx.run_until_parked();
        assert_eq!(*asked.lock().unwrap(), ["POST /Sessions/Logout true"]);
    }

    #[gpui_kit::test]
    fn log_out_waits_for_the_toggles_asked_before_it(cx: &mut TestAppContext) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let (release, held) = oneshot::channel::<()>();
        let held = Mutex::new(Some(held));
        let http = FakeHttpClient::create(move |request| {
            let path = request.uri().path().to_string();
            let toggle = path.contains("Items/");
            if path.contains("Played") || path.contains("Logout") {
                seen.lock()
                    .unwrap()
                    .push(format!("{} {path}", request.method()));
            }
            // the first toggle stays on the server, so the second waits its turn
            let held = (toggle && path.contains("Played")).then(|| held.lock().unwrap().take());
            async move {
                if let Some(Some(held)) = held {
                    let _ = held.await;
                }
                Ok(Response::builder().status(204).body(AsyncBody::empty())?)
            }
        });
        let session = Session {
            server: "http://jellyfin.test".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        let (expired, _) = futures::channel::mpsc::unbounded();
        let server = session.server.clone();
        let api = Api::new(http, session, server, "device".into(), expired);
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&crate::config::unloadable(), cx);
        });
        let series: Item = serde_json::from_str(r#"{"Id":"show","Name":"Show"}"#).unwrap();
        let view = cx.new(|cx| SeriesView::new(api.clone(), series, cx));
        cx.run_until_parked();
        view.update(cx, |view, cx| {
            toggle(view, &api, "show", Toggle::Played, cx);
            toggle(view, &api, "show", Toggle::Played, cx);
        });
        cx.update(|cx| {
            let sent = after_toggles(async {}, cx);
            revoke(api.clone(), sent, cx);
        });
        drop(view);
        cx.run_until_parked();
        assert_eq!(asked.lock().unwrap().len(), 1, "one held, one waiting");

        release.send(()).unwrap();
        cx.run_until_parked();
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 3, "{asked:?}");
        assert!(asked[2].ends_with("/Sessions/Logout"), "{asked:?}");
    }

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

    #[gpui_kit::test]
    fn an_update_being_swapped_in_is_not_cut_short_or_started_twice(cx: &mut TestAppContext) {
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
        });
        let mut app = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(config, window, cx));
            app = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app = app.expect("the window builds its view");
        cx.run_until_parked();

        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                assert!(app.allow_quit(window, cx));
                app.install = Install::Downloading;
                assert!(app.allow_quit(window, cx), "a download can be abandoned");
                app.check_for_updates(true, window, cx);
                assert!(app.install == Install::Downloading);
                app.install = Install::Swapping;
                assert!(!app.allow_quit(window, cx));
                app.check_for_updates(true, window, cx);
                app.install_update(crate::update::Update::example(), window, cx);
                assert!(app.install == Install::Swapping);
                app.install = Install::Done;
                assert!(app.allow_quit(window, cx));
            });
        });
    }

    #[gpui_kit::test]
    fn a_sign_in_that_cannot_be_saved_says_so(cx: &mut TestAppContext) {
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
        });
        let mut app = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(config, window, cx));
            app = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app = app.expect("the window builds its view");
        cx.run_until_parked();

        let login = app.read_with(cx, |app, _| match &app.screen {
            Screen::Login { view, .. } => view.clone(),
            Screen::Main(_) => panic!("no session was saved"),
        });
        let session = Session {
            server: "http://127.0.0.1:1".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        login.update(cx, |_, cx| cx.emit(LoggedIn(session)));
        // the writer is a real thread: once a later write is answered, the sign-in's is
        // too, before anything has polled for it
        app.read_with(cx, |app, _| drop(app.writer.save_now(&app.config, "test")));
        cx.run_until_parked();

        app.read_with(cx, |app, _| assert!(matches!(app.screen, Screen::Main(_))));
        // Watch stats twice over is one page, so one Back leaves it
        cx.update(|window, cx| {
            app.update(cx, |app, cx| {
                app.open_stats(window, cx);
                app.open_stats(window, cx);
                let Screen::Main(main) = &app.screen else {
                    panic!("signed in");
                };
                assert_eq!(main.details.len(), 1);
            });
        });
        // the configuration that would not load, then the sign-in
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(shown, 2);
    }

    #[gpui_kit::test]
    fn a_burst_of_pushes_reloads_home_once(cx: &mut TestAppContext) {
        let resumes = Arc::new(Mutex::new(0));
        let seen = resumes.clone();
        let http = FakeHttpClient::create(move |request| {
            if request.uri().path().ends_with("/UserItems/Resume") {
                *seen.lock().unwrap() += 1;
            }
            async {
                Ok(Response::builder()
                    .status(200)
                    .body(AsyncBody::from(r#"{"Items":[]}"#.to_string()))?)
            }
        });
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            cx.set_http_client(http);
            crate::theme::init(&config, cx);
        });
        let mut app = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(config, window, cx));
            app = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app = app.expect("the window builds its view");
        cx.run_until_parked();
        let login = app.read_with(cx, |app, _| match &app.screen {
            Screen::Login { view, .. } => view.clone(),
            Screen::Main(_) => panic!("no session was saved"),
        });
        let session = Session {
            server: "http://127.0.0.1:1".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        login.update(cx, |_, cx| cx.emit(LoggedIn(session)));
        app.read_with(cx, |app, _| drop(app.writer.save_now(&app.config, "test")));
        cx.run_until_parked();

        let before = *resumes.lock().unwrap();
        for _ in 0..10 {
            app.update(cx, |app, cx| {
                app.on_server_event(ServerEvent::UserDataChanged(Vec::new()), cx);
            });
            cx.run_until_parked();
        }
        assert_eq!(*resumes.lock().unwrap(), before, "not once per push");

        cx.executor().advance_clock(Duration::from_millis(600));
        cx.run_until_parked();
        assert_eq!(*resumes.lock().unwrap(), before + 1);
    }

    #[gpui_kit::test]
    fn a_held_disk_does_not_hold_up_sign_in(cx: &mut TestAppContext) {
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
        });
        let mut app = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| AppView::new(config, window, cx));
            app = Some(view.clone());
            Root::new(view, window, cx)
        });
        let app = app.expect("the window builds its view");
        cx.run_until_parked();

        let (release, gate) = std::sync::mpsc::channel::<()>();
        app.update(cx, |app, _| {
            let held = move |_: &Config| gate.recv().map_err(std::io::Error::other);
            let real = std::mem::replace(&mut app.writer, config::Writer::writing(held).0);
            // ending its thread would wake the app from outside the test's scheduler
            std::mem::forget(real);
        });
        let login = app.read_with(cx, |app, _| match &app.screen {
            Screen::Login { view, .. } => view.clone(),
            Screen::Main(_) => panic!("no session was saved"),
        });
        let session = Session {
            server: "http://127.0.0.1:1".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        login.update(cx, |_, cx| cx.emit(LoggedIn(session)));
        cx.run_until_parked();

        app.read_with(cx, |app, _| assert!(matches!(app.screen, Screen::Main(_))));
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(shown, 1, "nothing is known of the write yet");

        cx.executor().advance_clock(config::BARRIER);
        cx.run_until_parked();
        let shown = cx.update(|window, cx| window.notifications(cx).len());
        assert_eq!(shown, 2, "a write that never ends is said");
        drop(release);
    }
}
