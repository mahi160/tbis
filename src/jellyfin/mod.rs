//! Jellyfin server client: `types` holds the data, `media` its format tags, `subtitles`
//! how the Player loads them, `api` the signed-in client, `playback` stream negotiation
//! and play reports, `images` its image URLs, `auth` sign-in, and `socket` server
//! notifications.
//! This file holds the shared request helpers.

mod api;
mod auth;
mod images;
mod media;
mod playback;
mod socket;
mod subtitles;
mod types;

pub use api::Api;
pub use auth::{
    login, public_users, quick_connect_initiate, quick_connect_login, quick_connect_poll,
};
pub use images::blurred;
pub use playback::step_below;
pub use socket::{LibraryChange, Listener, ServerEvent, listen};
pub use subtitles::{Fetched, ServerStream};
pub use types::*;

use std::sync::Arc;

use anyhow::{Result, anyhow};
use gpui_kit::http_client::{AsyncBody, HttpClient, Request, Response, Url};
use serde::de::DeserializeOwned;

/// Adds `http://` when no scheme is given and trims trailing slashes.
pub fn normalize_server(input: &str) -> String {
    let s = input.trim().trim_end_matches('/');
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        s.to_string()
    } else {
        format!("http://{s}")
    }
}

/// True when `server` (already normalized) is plain HTTP to a host outside private
/// networks: sign-in details would cross the internet unencrypted.
pub fn is_unencrypted_remote(server: &str) -> bool {
    let Ok(url) = Url::parse(server) else {
        return false;
    };
    if url.scheme() != "http" {
        return false;
    }
    match url.host() {
        Some(url::Host::Ipv4(ip)) => {
            // 100.64.0.0/10 is carrier-grade NAT space, used by Tailscale
            let cgnat = ip.octets()[0] == 100 && (64..128).contains(&ip.octets()[1]);
            !(ip.is_private() || ip.is_loopback() || ip.is_link_local() || cgnat)
        }
        Some(url::Host::Ipv6(ip)) => !(ip.is_loopback() || ip.is_unique_local()),
        Some(url::Host::Domain(name)) => {
            let name = name.to_ascii_lowercase();
            // a bare name (no dot) or .local/.lan/.home is a machine on the local network
            name.contains('.')
                && name != "localhost"
                && ![".local", ".lan", ".home", ".internal", ".ts.net"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
        None => false,
    }
}

fn auth_header(device_id: &str, token: Option<&str>) -> String {
    // `platform` builds for these three only
    let device = if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "Windows"
    } else {
        "Linux"
    };
    let mut header = format!(
        r#"MediaBrowser Client="tbis", Device="{device}", DeviceId="{device_id}", Version="{}""#,
        env!("CARGO_PKG_VERSION")
    );
    if let Some(token) = token {
        header.push_str(&format!(r#", Token="{token}""#));
    }
    header
}

/// The most read for any answer but a whole Library or the watch history, far above
/// what a season or a page of results needs.
const MAX_JSON: u64 = 32 << 20;

async fn read_json<T: DeserializeOwned>(response: Response<AsyncBody>) -> Result<T> {
    read_json_within(response, MAX_JSON).await
}

async fn read_json_within<T: DeserializeOwned>(
    response: Response<AsyncBody>,
    limit: u64,
) -> Result<T> {
    let bytes = crate::body::read_limited(response, limit).await?;
    Ok(serde_json::from_slice(&bytes)?)
}

/// Sends a request and checks for a success status, shared by every request path
/// that reports errors as `anyhow::Error` (login's is user-facing text instead).
async fn send(
    http: &Arc<dyn HttpClient>,
    request: Request<AsyncBody>,
) -> Result<Response<AsyncBody>> {
    let response = http.send(request).await.map_err(|err| {
        // reqwest's message embeds the full URL (server, user id, token-bearing query); keep only the cause
        let cause = err
            .chain()
            .map(|cause| cause.to_string())
            .filter(|cause| !cause.contains("://"))
            .last()
            .map(|cause| format!(": {cause}"))
            .unwrap_or_default();
        anyhow!("Can't reach the server{cause}")
    })?;
    if !response.status().is_success() {
        return Err(HttpStatus(response.status().as_u16()).into());
    }
    Ok(response)
}

/// Whether asking again could answer differently: a transport failure or a busy
/// server, not a refusal or a response too large to accept.
pub fn is_transient(err: &anyhow::Error) -> bool {
    if err.is::<SessionExpired>() {
        return false;
    }
    if let Some(HttpStatus(status)) = err.downcast_ref() {
        return matches!(status, 408 | 429) || *status >= 500;
    }
    (err.downcast_ref::<std::io::Error>())
        .is_none_or(|err| err.kind() != std::io::ErrorKind::InvalidData)
}

/// Non-success status from the server.
#[derive(Debug)]
struct HttpStatus(u16);

impl std::fmt::Display for HttpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "HTTP {}", self.0)
    }
}

impl std::error::Error for HttpStatus {}

/// Server rejected the saved token (HTTP 401); `Api` also signals its `expired` channel.
#[derive(Debug)]
pub struct SessionExpired;

impl std::fmt::Display for SessionExpired {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("Your session expired. Sign in again.")
    }
}

impl std::error::Error for SessionExpired {}

#[cfg(test)]
pub(crate) mod tests {
    use super::{Api, Session, is_unencrypted_remote, normalize_server};
    use std::io::{BufRead as _, BufReader, Read as _, Write as _};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread::JoinHandle;
    use std::time::{Duration, Instant};

    #[derive(Clone)]
    pub(crate) struct Request {
        /// The request line and headers.
        pub(crate) head: String,
        pub(crate) method: String,
        /// Path and query.
        pub(crate) target: String,
        pub(crate) body: String,
    }

    impl Request {
        /// The request line.
        pub(crate) fn line(&self) -> &str {
            self.head.lines().next().unwrap_or_default()
        }

        /// The JSON body; `Null` when there is none.
        pub(crate) fn json(&self) -> serde_json::Value {
            serde_json::from_str(&self.body).unwrap_or_default()
        }
    }

    /// How long the server waits on a silent client, and a drop on its handler.
    const PATIENCE: Duration = Duration::from_secs(5);

    /// A running scripted server; reads as its URL. Dropping it stops the thread, and a
    /// panic in its handler fails the test then.
    pub(crate) struct Server {
        url: String,
        address: SocketAddr,
        stopping: Arc<AtomicBool>,
        thread: Option<JoinHandle<()>>,
    }

    impl std::ops::Deref for Server {
        type Target = str;

        fn deref(&self) -> &str {
            &self.url
        }
    }

    impl std::fmt::Display for Server {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            f.write_str(&self.url)
        }
    }

    impl Drop for Server {
        fn drop(&mut self) {
            let Some(thread) = self.thread.take() else {
                return;
            };
            self.stopping.store(true, Ordering::SeqCst);
            // wakes `accept`
            drop(TcpStream::connect(self.address));
            let deadline = Instant::now() + PATIENCE;
            while !thread.is_finished() {
                if Instant::now() >= deadline {
                    assert!(std::thread::panicking(), "a handler never returned");
                    return;
                }
                std::thread::sleep(Duration::from_millis(1));
            }
            if let Err(panic) = thread.join()
                && !std::thread::panicking()
            {
                std::panic::resume_unwind(panic);
            }
        }
    }

    /// Reads one request; `None` when the client went away or said nothing.
    fn read_request(reader: &mut BufReader<TcpStream>) -> Option<Request> {
        let (mut head, mut line, mut length) = (String::new(), String::new(), 0);
        while reader.read_line(&mut line).ok()? > 2 {
            if let Some((name, value)) = line.split_once(':')
                && name.eq_ignore_ascii_case("content-length")
            {
                length = value.trim().parse().ok()?;
            }
            head.push_str(&line);
            line.clear();
        }
        let mut body = vec![0; length];
        reader.read_exact(&mut body).ok()?;
        let mut words = head.split_whitespace().map(String::from);
        let (method, target) = (words.next()?, words.next()?);
        Some(Request {
            head,
            method,
            target,
            body: String::from_utf8(body).ok()?,
        })
    }

    /// Serves one request at a time with `answer`'s status and body, a redirect's body
    /// being its `Location`.
    pub(crate) fn scripted_server(
        mut answer: impl FnMut(&Request) -> (u16, String) + Send + 'static,
    ) -> Server {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let stopping = Arc::new(AtomicBool::new(false));
        let stop = stopping.clone();
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let stream = stream.unwrap();
                stream.set_read_timeout(Some(PATIENCE)).unwrap();
                let mut reader = BufReader::new(stream);
                let Some(request) = read_request(&mut reader) else {
                    continue;
                };
                let (status, mut body) = answer(&request);
                let mut location = String::new();
                if (300..400).contains(&status) {
                    location = format!("Location: {body}\r\n");
                    body.clear();
                }
                let response = format!(
                    "HTTP/1.1 {status} Test\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                // a client that stopped waiting is not the test's failure
                let _ = reader.get_mut().write_all(response.as_bytes());
            }
        });
        Server {
            url: format!("http://{address}"),
            address,
            stopping,
            thread: Some(thread),
        }
    }

    #[test]
    fn a_scripted_server_stops_when_dropped_and_fails_its_test() {
        use futures::executor::block_on;
        let http = Arc::new(crate::http_client());
        let ask = |url: &str| {
            let request = gpui_kit::http_client::Request::builder()
                .uri(url)
                .body(gpui_kit::http_client::AsyncBody::empty())
                .unwrap();
            block_on(gpui_kit::http_client::HttpClient::send(&*http, request))
        };

        let server = scripted_server(|_| (200, String::new()));
        assert!(ask(&server).is_ok());
        let address = server.address;
        drop(server);
        assert!(TcpStream::connect(address).is_err(), "still listening");

        let failing = scripted_server(|_| panic!("unexpected request"));
        assert!(ask(&failing).is_err());
        let dropped = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| drop(failing)));
        assert!(dropped.is_err(), "the handler's panic was swallowed");
    }

    /// A signed-in client for `server`, and its session-expiry signal.
    pub(crate) fn api_for(server: &str) -> (Api, futures::channel::mpsc::UnboundedReceiver<()>) {
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: server.into(),
            user_id: "user".into(),
            user_name: "test".into(),
            token: "test-token".into(),
        };
        let http = Arc::new(crate::http_client());
        let api = Api::new(http, session, server.into(), "device".into(), tx);
        (api, rx)
    }

    /// Minimal fake Jellyfin: accepts password "right", or empty for passwordless "guest".
    pub(super) fn fake_server() -> Server {
        let mut server = scripted_server(|request| {
            let (head, body) = (&request.head, &request.body);
            let (status, body) = if head.starts_with("GET /System/Info/Public") {
                (200, r#"{"Version":"10.10.0"}"#)
            } else if head.starts_with("POST /Users/AuthenticateByName") {
                let mahi =
                    body.contains(r#""Username":"mahi""#) && body.contains(r#""Pw":"right""#);
                let guest = body.contains(r#""Username":"guest""#) && body.contains(r#""Pw":"""#);
                if (mahi || guest) && head.contains("DeviceId=\"dev\"") {
                    (
                        200,
                        r#"{"AccessToken":"tok","User":{"Id":"u1","Name":"mahi"}}"#,
                    )
                } else {
                    (401, "")
                }
            } else if head.starts_with("GET /MediaSegments/ep1") {
                (
                    200,
                    r#"{"Items":[{"Type":"Outro","StartTicks":12000000000,"EndTicks":13000000000},{"Type":"Recap","StartTicks":0,"EndTicks":100},{"Type":"Intro","StartTicks":300000000,"EndTicks":900000000}]}"#,
                )
            } else if head.starts_with("GET /Expired") {
                (401, "")
            } else {
                (404, "")
            };
            (status, body.to_string())
        });
        // as typed in the sign-in form: no scheme, a trailing slash
        server.url = format!("{}/", server.url.trim_start_matches("http://"));
        server
    }

    #[test]
    fn client_header_names_this_platform_and_keeps_the_device_id() {
        let device = match std::env::consts::OS {
            "macos" => "Mac",
            "windows" => "Windows",
            _ => "Linux",
        };
        for token in [None, Some("fake-token")] {
            let header = super::auth_header("stable-id", token);
            assert!(header.contains(&format!(r#"Device="{device}", DeviceId="stable-id""#)));
            assert_eq!(header.contains(r#"Token="fake-token""#), token.is_some());
        }
    }

    #[test]
    fn normalizes_server_input() {
        assert_eq!(
            normalize_server("192.168.1.5:8096/"),
            "http://192.168.1.5:8096"
        );
        assert_eq!(
            normalize_server("  https://jf.example.com//  "),
            "https://jf.example.com"
        );
        assert_eq!(normalize_server("HTTP://host"), "HTTP://host");
        assert_eq!(normalize_server("host/jellyfin/"), "http://host/jellyfin");
    }

    #[test]
    fn flags_only_unencrypted_public_servers() {
        for (server, expected) in [
            ("http://192.168.1.5:8096", false),
            ("http://100.100.1.2:8096", false),
            ("http://nas:8096", false),
            ("http://jellyfin.local", false),
            ("https://example.com", false),
            ("http://example.com:8096", true),
            ("http://8.8.8.8", true),
        ] {
            assert_eq!(is_unencrypted_remote(server), expected, "{server}");
        }
    }
}
