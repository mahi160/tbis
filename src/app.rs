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

    /// Log out from the menu: also ends the token on the server. An expired session
    /// goes straight to `log_out`, its token already rejected.
    fn sign_out(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Screen::Main(main) = &self.screen {
            revoke(main.api.clone(), main.reports.flush(), cx);
        }
        self.log_out(window, cx);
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

    use super::{Api, AppView, Session, revoke};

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
}
