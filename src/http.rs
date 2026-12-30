//! The app's HTTP client: reqwest, trusting what the system trusts, with a limit on how
//! long a response may stall.

use std::pin::Pin;
use std::sync::LazyLock;
use std::task::{Context as TaskContext, Poll};
use std::time::Duration;

use futures::{AsyncRead, future::BoxFuture};
use gpui_kit::http_client::{
    AsyncBody, HttpClient, RedirectPolicy, Request, Response, Url, http::HeaderValue,
};
use gpui_kit_native_http::ReqwestClient;
use reqwest::redirect;
use rustls_platform_verifier::ConfigVerifierExt as _;

/// Give up on a response after this long without receiving data.
const HTTP_IDLE_TIMEOUT: Duration = Duration::from_secs(30);

const USER_AGENT: &str = concat!("tbis/", env!("CARGO_PKG_VERSION"));

/// The Tokio runtime requests and the server socket run on; GPUI has its own executor.
pub(crate) fn runtime() -> &'static tokio::runtime::Runtime {
    static RUNTIME: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .expect("failed to start the network runtime")
    });
    &RUNTIME
}

/// TLS for HTTP and wss://: the operating system decides which certificates to trust.
pub(crate) fn tls_config() -> Result<rustls::ClientConfig, rustls::Error> {
    // fails only if a provider is already installed
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    rustls::ClientConfig::with_platform_verifier()
}

/// reqwest decides about redirects per client and GPUI per request, so there is one of
/// each.
pub(crate) struct TimedHttpClient {
    following: ReqwestClient,
    staying: ReqwestClient,
    user_agent: HeaderValue,
}

impl HttpClient for TimedHttpClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        Some(&self.user_agent)
    }

    fn proxy(&self) -> Option<&Url> {
        None // reqwest takes the system's by itself
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, anyhow::Result<Response<AsyncBody>>> {
        let client = match request.extensions().get::<RedirectPolicy>() {
            Some(RedirectPolicy::NoFollow) => &self.staying,
            _ => &self.following,
        };
        let response = client.send(request);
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
        let _runtime = runtime().enter();
        Pin::new(&mut self.0).poll_read(cx, buf)
    }
}

pub(crate) fn http_client() -> TimedHttpClient {
    TimedHttpClient {
        following: reqwest_client(redirect::Policy::default()),
        staying: reqwest_client(redirect::Policy::none()),
        user_agent: HeaderValue::from_static(USER_AGENT),
    }
}

fn reqwest_client(redirects: redirect::Policy) -> ReqwestClient {
    let client = reqwest::Client::builder()
        .use_preconfigured_tls(tls_config().expect("no TLS certificate verifier"))
        .user_agent(USER_AGENT)
        .redirect(redirects)
        .connect_timeout(Duration::from_secs(10))
        .read_timeout(HTTP_IDLE_TIMEOUT)
        // drop connections that went silently bad (NAT timeouts) instead of reusing them
        .tcp_keepalive(Duration::from_secs(30))
        .pool_idle_timeout(Duration::from_secs(30))
        .http2_keep_alive_interval(Duration::from_secs(15))
        .http2_keep_alive_timeout(Duration::from_secs(10))
        .http2_keep_alive_while_idle(true)
        .build()
        .expect("failed to build HTTP client");
    // the wrapper keeps the runtime it is made in
    let _runtime = runtime().enter();
    client.into()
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
