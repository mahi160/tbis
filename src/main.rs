#![cfg_attr(
    all(target_os = "windows", not(debug_assertions)),
    windows_subsystem = "windows"
)]

mod app;
mod artwork;
mod assets;
mod backdrops;
mod body;
mod components;
mod config;
mod design;
mod detail;
mod embed;
mod fonts;
mod freshness;
mod home;
mod http;
mod jellyfin;
mod language;
mod library;
mod log;
mod login;
mod movie;
mod mpv;
mod nav;
mod now_playing;
mod platform;
mod player;
mod search;
mod series;
mod settings;
mod shaders;
mod shortcuts;
mod stats;
mod support_dir;
mod theme;
mod theme_editor;
mod update;
mod user_data;

use std::sync::Arc;

use gpui_kit::component::{Root, TitleBar};
use gpui_kit::*;

pub(crate) use http::http_client;

actions!(tbis, [Quit, CloseWindow, Hide]);

/// `secondary-<key>`: cmd on macOS, ctrl elsewhere. gpui's `KeyBinding::new`
/// rejects the `secondary-` alias, so resolve it at compile time.
macro_rules! secondary {
    ($key:literal) => {
        if cfg!(target_os = "macos") {
            concat!("cmd-", $key)
        } else {
            concat!("ctrl-", $key)
        }
    };
}

/// Poster grids open hundreds of sockets at once; macOS apps default to 256 files.
#[cfg(unix)]
fn raise_open_file_limit() {
    const WANTED: libc::rlim_t = 10240; // macOS OPEN_MAX
    let mut limit = libc::rlimit {
        rlim_cur: 0,
        rlim_max: 0,
    };
    unsafe {
        if libc::getrlimit(libc::RLIMIT_NOFILE, &mut limit) == 0 && limit.rlim_cur < WANTED {
            limit.rlim_cur = WANTED.min(limit.rlim_max);
            if libc::setrlimit(libc::RLIMIT_NOFILE, &limit) != 0 {
                crate::log::write(&format!(
                    "could not raise open file limit: {}",
                    std::io::Error::last_os_error()
                ));
            }
        }
    }
}

fn main() {
    // Claimed before anything reads the config, and held until exit. Before `platform::init`,
    // so a refused launch leaves the running instance's log and update files alone.
    // The Windows self-test only loads libmpv and exits, so it runs beside an open app.
    let self_test = cfg!(windows) && std::env::args_os().any(|argument| argument == "--self-test");
    let instance = (!self_test).then(support_dir::claim);
    if matches!(instance, Some(Ok(None))) {
        crate::log::write("tbis is already running");
        return;
    }
    let _platform = platform::init();
    // a filesystem without locks must not stop the app from ever launching
    let lock_failure = match &instance {
        Some(Err(err)) => {
            crate::log::write(&format!("could not lock the data folder: {err}"));
            Some(err.kind())
        }
        _ => None,
    };

    #[cfg(unix)]
    raise_open_file_limit();

    // only as the folder's owner: another instance may be showing one
    if matches!(instance, Some(Ok(Some(_)))) {
        player::remove_fetched_copies();
    }

    let artwork = support_dir::artwork_dir();
    let stored = artwork.clone();
    std::thread::spawn(move || artwork::trim(&stored, artwork::MAX_STORED));

    gpui_kit::application()
        .with_http_client(Arc::new(artwork::ArtworkCache::new(
            Arc::new(http_client()),
            artwork,
        )))
        .with_assets(assets::Assets)
        .run(move |cx| {
            gpui_kit::init(cx);
            fonts::embed(cx).expect("failed to embed fonts");
            let mut config = config::load();
            if let Some(err) = lock_failure {
                config = config::without_ownership(config, &err.into());
            }
            theme::init(&config, cx);

            cx.bind_keys([
                KeyBinding::new(secondary!("q"), Quit, None),
                KeyBinding::new(secondary!("w"), CloseWindow, None),
                #[cfg(target_os = "macos")]
                KeyBinding::new("cmd-h", Hide, None),
                KeyBinding::new(secondary!("f"), app::FocusSearch, None),
                KeyBinding::new(secondary!("["), app::GoBack, Some("!Input")),
                KeyBinding::new(secondary!("1"), app::ShowHome, Some("!Input")),
                KeyBinding::new(secondary!("2"), app::ShowMovies, Some("!Input")),
                KeyBinding::new(secondary!("3"), app::ShowSeries, Some("!Input")),
            ]);
            cx.on_action(|_: &Hide, cx| cx.hide());
            components::browse::bind_keys(cx);
            player::bind_keys(cx);
            shortcuts::bind_keys(cx);

            cx.spawn(async move |cx| {
                let min = design::window::MIN;
                let saved = config.window;
                let window_bounds = cx.update(|cx| {
                    let displays: Vec<_> =
                        cx.displays().iter().map(|d| d.visible_bounds()).collect();
                    saved
                        .and_then(|w| w.restore(&displays, min))
                        .unwrap_or_else(|| {
                            WindowBounds::Windowed(Bounds::centered(
                                None,
                                design::window::DEFAULT,
                                cx,
                            ))
                        })
                });
                let options = WindowOptions {
                    window_bounds: Some(window_bounds),
                    window_min_size: Some(min),
                    // names the desktop entry, for the dock and window icon on Linux
                    app_id: Some(update::APP_ID.into()),
                    // recentre traffic lights in 52px title bar (app.rs)
                    titlebar: Some(TitlebarOptions {
                        traffic_light_position: design::window::TRAFFIC_LIGHTS,
                        ..TitleBar::title_bar_options()
                    }),
                    ..TitleBar::window_options()
                };
                let main = cx
                    .open_window(options, |window, cx| {
                        platform::window::prepare(window);
                        let view = cx.new(|cx| app::AppView::new(config, window, cx));
                        cx.new(|cx| Root::new(view, window, cx))
                    })
                    .await
                    .expect("failed to open window");
                cx.update(|cx| {
                    // closing the main window quits; closing PiP does not
                    cx.on_window_closed(move |cx, id| {
                        if id == main.window_id() {
                            cx.quit();
                        }
                    })
                    .detach();
                    cx.activate(true);
                });
            })
            .detach();
        });
}
