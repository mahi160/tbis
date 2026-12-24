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

use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context as TaskContext, Poll};

use futures::{AsyncRead, future::BoxFuture};
use gpui_kit::component::{Root, TitleBar};
use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use gpui_kit::*;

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

/// Give up on a response after this long without receiving data.
const HTTP_IDLE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

struct TimedHttpClient(reqwest_client::ReqwestClient);

impl HttpClient for TimedHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        self.0.user_agent()
    }

    fn proxy(&self) -> Option<&Url> {
        self.0.proxy()
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let response = self.0.send(request);
        Box::pin(async move {
            Ok(response
                .await?
                .map(|body| AsyncBody::from_reader(TimedBody(body))))
        })
    }
}

struct TimedBody(AsyncBody);

impl AsyncRead for TimedBody {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut TaskContext<'_>,
        buf: &mut [u8],
    ) -> Poll<std::io::Result<usize>> {
        // Reqwest sends on Tokio, but GPUI polls the response body on its own executor.
        let _runtime = reqwest_client::runtime().enter();
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

fn http_client() -> TimedHttpClient {
    TimedHttpClient(
        reqwest_client::ReqwestClient::proxy_user_agent_and_read_timeout(
            None,
            concat!("tbis/", env!("CARGO_PKG_VERSION")),
            Some(HTTP_IDLE_TIMEOUT),
        )
        .expect("failed to build HTTP client"),
    )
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
    if let Some(Err(err)) = &instance {
        crate::log::write(&format!("could not lock the data folder: {err}"));
    }

    #[cfg(unix)]
    raise_open_file_limit();

    let artwork = support_dir::artwork_dir();
    let stored = artwork.clone();
    std::thread::spawn(move || artwork::trim(&stored, artwork::MAX_STORED));

    gpui_kit::application()
        .with_http_client(Arc::new(artwork::ArtworkCache::new(
            Arc::new(http_client()),
            artwork,
        )))
        .with_assets(assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            fonts::embed(cx).expect("failed to embed fonts");
            let config = config::load();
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
                    let displays: Vec<_> = cx.displays().iter().map(|d| d.bounds()).collect();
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

#[cfg(test)]
mod tests {
    use gpui_kit::http_client::HttpClient as _;
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    #[test]
    fn reads_http_response_body_outside_tokio() {
        use futures::AsyncReadExt as _;
        use std::io::{BufRead, BufReader, Write};

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut request = BufReader::new(stream);
            let mut line = String::new();
            loop {
                line.clear();
                assert_ne!(request.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
            }
            request
                .get_mut()
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok")
                .unwrap();
        });
        let body = futures::executor::block_on(async {
            let mut response = super::http_client()
                .get(&url, Default::default(), false)
                .await
                .unwrap();
            let mut body = String::new();
            response.body_mut().read_to_string(&mut body).await.unwrap();
            body
        });
        server.join().unwrap();
        assert_eq!(body, "ok");
    }

    #[test]
    fn asks_for_compression_and_limits_what_it_unpacks_to() {
        use std::io::{BufRead, BufReader, Write};

        // 10,000 `a`s, gzipped
        const PACKED: &[u8] = b"\x1f\x8b\x08\x00\x00\x00\x00\x00\x02\xff\xed\xc1\x01\x0d\x00\x00\x00\xc2\
            \xa0\xac\xef\x5f\xc2\x1c\x6e\x40\x01\x00\x00\x00\x00\x00\x00\x00\x00\xc0\xbf\x01\x97\xd4\x7e\
            \x46\x10\x27\x00\x00";
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let server = std::thread::spawn(move || {
            let asked: Vec<bool> = (0..2)
                .map(|_| {
                    let (stream, _) = listener.accept().unwrap();
                    let mut request = BufReader::new(stream);
                    let (mut line, mut asked) = (String::new(), false);
                    while line != "\r\n" {
                        line.clear();
                        assert_ne!(request.read_line(&mut line).unwrap(), 0);
                        asked |= line.to_ascii_lowercase().trim() == "accept-encoding: gzip";
                    }
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n",
                        PACKED.len()
                    );
                    request.get_mut().write_all(head.as_bytes()).unwrap();
                    request.get_mut().write_all(PACKED).unwrap();
                    asked
                })
                .collect();
            asked
        });
        let read = |limit| {
            futures::executor::block_on(async {
                let response = super::http_client()
                    .get(&url, Default::default(), false)
                    .await
                    .unwrap();
                crate::body::read_limited(response, limit).await
            })
        };
        let (whole, cut) = (read(10_000), read(1_000));
        assert_eq!(server.join().unwrap(), [true, true]);
        assert_eq!(whole.unwrap(), vec![b'a'; 10_000]);
        // far under the limit on the wire, far over it unpacked
        assert!(cut.is_err());
    }

    #[test]
    fn stalled_http_response_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let (release, wait) = std::sync::mpsc::channel::<()>();
        let server = std::thread::spawn(move || {
            let (_stream, _) = listener.accept().unwrap();
            let _ = wait.recv_timeout(Duration::from_secs(45));
        });
        let start = Instant::now();
        let result =
            futures::executor::block_on(super::http_client().get(&url, Default::default(), false));
        let elapsed = start.elapsed();
        let _ = release.send(());
        server.join().unwrap();
        assert!(result.is_err(), "a stalled response must time out");
        assert!(elapsed >= super::HTTP_IDLE_TIMEOUT - Duration::from_secs(1));
        assert!(elapsed < Duration::from_secs(45));
    }
}
