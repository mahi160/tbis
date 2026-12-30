use std::sync::Arc;

use anyhow::Result;
use gpui_kit::http_client::http::request::Builder;
use gpui_kit::http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, Response, Url,
};
use serde::Deserialize;

use super::types::{PublicUser, Session};
use super::{auth_header, normalize_server, read_json, send};

#[derive(Deserialize)]
struct PublicSystemInfo {
    #[serde(rename = "Version")]
    _version: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthResult {
    access_token: String,
    user: AuthUser,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthUser {
    id: String,
    name: String,
}

/// Users the server lists on its sign-in screen; empty when it hides them.
pub async fn public_users(
    http: Arc<dyn HttpClient>,
    server_input: &str,
) -> Result<Vec<PublicUser>> {
    let server = server_url(server_input).map_err(anyhow::Error::msg)?;
    let request = Request::builder()
        .uri(format!("{server}/Users/Public"))
        .body(AsyncBody::empty())?;
    read_json(send(&http, request).await?).await
}

/// The normalized `server_input`, if endpoint paths can be appended to it: an HTTP(S)
/// host, with a path at most. The errors never repeat the input, which may hold a
/// password.
fn server_url(server_input: &str) -> Result<String, String> {
    let server = normalize_server(server_input);
    let invalid = "Enter the server's address, such as 192.168.1.5:8096.";
    // a second "://" is another scheme, which `normalize_server` put `http` in front of
    if server.matches("://").count() != 1
        || server.contains(char::is_whitespace)
        // a bare "http://" normalizes to "http://http:"
        || server.ends_with(':')
    {
        return Err(invalid.into());
    }
    let url = Url::parse(&server).map_err(|_| invalid)?;
    if url.host_str().is_none_or(str::is_empty) {
        return Err(invalid.into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Leave the username and password out of the server address.".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(
            "Enter the server address without the part from ? or #: up to /web, not including it."
                .into(),
        );
    }
    Ok(server)
}

/// Why a sign-in request got no usable answer.
enum Refused {
    Unbuilt,
    Unreachable,
    Status(u16),
}

/// Sends a sign-in request without following redirects: a 307/308 would replay the
/// password or secret at whatever address the server names.
async fn sign_in_request(
    http: &Arc<dyn HttpClient>,
    request: Builder,
    body: AsyncBody,
) -> Result<Response<AsyncBody>, Refused> {
    let request = request
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(body)
        .map_err(|_| Refused::Unbuilt)?;
    let response = http.send(request).await.map_err(|_| Refused::Unreachable)?;
    let status = response.status();
    if !status.is_success() {
        return Err(Refused::Status(status.as_u16()));
    }
    Ok(response)
}

/// Checks the server is Jellyfin, then signs in. Errors are user-facing messages.
pub async fn login(
    http: Arc<dyn HttpClient>,
    server_input: &str,
    username: &str,
    password: &str,
    device_id: &str,
) -> Result<Session, String> {
    if server_input.trim().is_empty() {
        return Err("Enter a server URL.".into());
    }
    if username.trim().is_empty() {
        return Err("Enter a username.".into());
    }
    let server = server_url(server_input)?;

    let unreachable = || format!("Cannot reach server at {server}.");
    let not_jellyfin = || format!("No Jellyfin server found at {server}.");
    // a redirect stops here, before the password goes anywhere: an `http` address the
    // server moves to `https` must not receive it in clear text first
    let redirected = |sent: &str| {
        format!(
            "The server redirected sign-in, {sent}. \
             Open {server} in a browser, then enter the address it ends up at, up to /web."
        )
    };
    let probe = Request::builder().uri(format!("{server}/System/Info/Public"));
    let response = sign_in_request(&http, probe, AsyncBody::empty())
        .await
        .map_err(|refused| match refused {
            Refused::Unreachable => unreachable(),
            Refused::Status(300..=399) => redirected("so your password was not sent"),
            Refused::Unbuilt | Refused::Status(_) => not_jellyfin(),
        })?;
    read_json::<PublicSystemInfo>(response)
        .await
        .map_err(|_| not_jellyfin())?;

    let body = serde_json::json!({ "Username": username.trim(), "Pw": password }).to_string();
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{server}/Users/AuthenticateByName"))
        .header("Content-Type", "application/json")
        .header("Authorization", auth_header(device_id, None));
    let response = sign_in_request(&http, request, AsyncBody::from(body))
        .await
        .map_err(|refused| match refused {
            Refused::Unbuilt => not_jellyfin(),
            Refused::Unreachable => unreachable(),
            // the server has had it, unlike whatever it redirects to
            Refused::Status(300..=399) => {
                redirected("and tbis did not send your password on to the new address")
            }
            Refused::Status(401) => "Incorrect username or password.".into(),
            Refused::Status(status) => format!("Sign in failed (HTTP {status})."),
        })?;
    let auth: AuthResult = read_json(response)
        .await
        .map_err(|_| "Sign in failed: unexpected response from server.".to_string())?;

    Ok(Session {
        server,
        user_id: auth.user.id,
        user_name: auth.user.name,
        token: auth.access_token,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct QuickConnectResult {
    authenticated: bool,
    secret: String,
    code: String,
}

const QUICK_CONNECT_UNEXPECTED: &str = "Quick Connect failed: unexpected response from server.";

/// Quick Connect requests don't follow redirects; this never names the secret.
fn quick_connect_redirected(server: &str) -> String {
    format!(
        "The server redirected Quick Connect, so sign-in was stopped. \
         Open {server} in a browser, then enter the address it ends up at, up to /web."
    )
}

/// Requests a fresh Quick Connect code; `(server, secret, code)`, `server` normalized
/// so callers don't redo it for the poll/login calls that follow.
pub async fn quick_connect_initiate(
    http: Arc<dyn HttpClient>,
    server_input: &str,
    device_id: &str,
) -> Result<(String, String, String), String> {
    let server = server_url(server_input)?;
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{server}/QuickConnect/Initiate"))
        .header("Authorization", auth_header(device_id, None));
    let response = sign_in_request(&http, request, AsyncBody::empty())
        .await
        .map_err(|refused| match refused {
            Refused::Unbuilt => "Quick Connect request failed.".into(),
            Refused::Unreachable => format!("Cannot reach server at {server}."),
            Refused::Status(300..=399) => quick_connect_redirected(&server),
            Refused::Status(401) => "Quick Connect is turned off on this server.".into(),
            Refused::Status(status) => format!("Quick Connect failed (HTTP {status})."),
        })?;
    let result: QuickConnectResult = read_json(response)
        .await
        .map_err(|_| QUICK_CONNECT_UNEXPECTED.to_string())?;
    Ok((server, result.secret, result.code))
}

/// Polls once; `Ok(true)` once the user approved it on another device, `Err` once the
/// code expires or the server otherwise rejects it.
pub async fn quick_connect_poll(
    http: Arc<dyn HttpClient>,
    server: &str,
    secret: &str,
) -> Result<bool, String> {
    let request = Request::builder().uri(format!("{server}/QuickConnect/Connect?secret={secret}"));
    let response = sign_in_request(&http, request, AsyncBody::empty())
        .await
        .map_err(|refused| match refused {
            Refused::Unbuilt => "Quick Connect request failed.".into(),
            Refused::Unreachable => "Cannot reach server.".into(),
            Refused::Status(300..=399) => quick_connect_redirected(server),
            Refused::Status(404) => "Quick Connect code expired.".into(),
            Refused::Status(status) => format!("Quick Connect failed (HTTP {status})."),
        })?;
    let result: QuickConnectResult = read_json(response)
        .await
        .map_err(|_| QUICK_CONNECT_UNEXPECTED.to_string())?;
    Ok(result.authenticated)
}

/// Completes sign-in once `quick_connect_poll` reports approval.
pub async fn quick_connect_login(
    http: Arc<dyn HttpClient>,
    server: &str,
    secret: &str,
    device_id: &str,
) -> Result<Session, String> {
    let body = serde_json::json!({ "Secret": secret }).to_string();
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{server}/Users/AuthenticateWithQuickConnect"))
        .header("Content-Type", "application/json")
        .header("Authorization", auth_header(device_id, None));
    let response = sign_in_request(&http, request, AsyncBody::from(body))
        .await
        .map_err(|refused| match refused {
            Refused::Unbuilt => "Quick Connect failed.".into(),
            Refused::Unreachable => "Cannot reach server.".into(),
            Refused::Status(300..=399) => quick_connect_redirected(server),
            Refused::Status(status) => format!("Quick Connect sign-in failed (HTTP {status})."),
        })?;
    let auth: AuthResult = read_json(response)
        .await
        .map_err(|_| QUICK_CONNECT_UNEXPECTED.to_string())?;
    Ok(Session {
        server: server.to_string(),
        user_id: auth.user.id,
        user_name: auth.user.name,
        token: auth.access_token,
    })
}

#[cfg(test)]
mod tests {
    use super::{login, quick_connect_initiate, quick_connect_login, quick_connect_poll};
    use crate::jellyfin::tests::{Server, fake_server, scripted_server};
    use gpui_kit::http_client::{AsyncBody, HttpClient as _, Request};
    use std::io::ErrorKind;
    use std::net::TcpListener;
    use std::sync::Arc;

    /// Answers the public-info probe and redirects everything else to `target`.
    fn redirecting_server(status: u16, target: String) -> Server {
        scripted_server(move |request| {
            if request.head.starts_with("GET /System/Info/Public") {
                (200, r#"{"Version":"10.10.0"}"#.into())
            } else {
                (status, format!("{target}/x"))
            }
        })
    }

    /// A second origin that nothing may reach; `untouched` checks for a pending connection.
    fn second_origin() -> (TcpListener, String) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        (listener, url)
    }

    fn untouched(listener: &TcpListener) -> bool {
        matches!(listener.accept(), Err(err) if err.kind() == ErrorKind::WouldBlock)
    }

    #[test]
    fn credentials_are_never_sent_to_a_redirect_target() {
        const SECRET: &str = "fake-quick-connect-secret";
        let http = Arc::new(crate::http_client());
        for status in [301, 302, 303, 307, 308] {
            let (other, target) = second_origin();
            let server = redirecting_server(status, target);
            use futures::executor::block_on;

            let errors = [
                block_on(login(http.clone(), &server, "mahi", "fake-password", "dev")).unwrap_err(),
                block_on(quick_connect_initiate(http.clone(), &server, "dev")).unwrap_err(),
                block_on(quick_connect_poll(http.clone(), &server, SECRET)).unwrap_err(),
                block_on(quick_connect_login(http.clone(), &server, SECRET, "dev")).unwrap_err(),
            ];

            assert!(untouched(&other), "{status} was followed");
            for error in errors {
                assert!(error.contains("redirected"), "{status}: {error}");
                // the server redirected the POST itself, so it did receive the password
                assert!(!error.contains("was not sent"), "{status}: {error}");
                assert!(error.contains("up to /web"), "{status}: {error}");
                assert!(!error.contains(SECRET) && !error.contains("fake-password"));
            }
        }

        // control: without the policy the same client does follow, so the check can fail
        let (other, target) = second_origin();
        other.set_nonblocking(false).unwrap();
        let server = redirecting_server(307, target);
        let reached = std::thread::spawn(move || other.accept().is_ok());
        let request = Request::builder()
            .uri(format!("{server}/control"))
            .body(AsyncBody::empty())
            .unwrap();
        let _ = futures::executor::block_on(http.send(request));
        assert!(reached.join().unwrap());
    }

    /// The `http` address a server moves to `https`: every request is sent elsewhere,
    /// where the public-info probe would pass.
    #[test]
    fn a_redirecting_address_never_receives_the_password() {
        let moved_to = scripted_server(|_| (200, r#"{"Version":"10.10.0"}"#.into()));
        let (seen_tx, seen) = std::sync::mpsc::channel();
        let server = scripted_server(move |request| {
            seen_tx.send(request.line().to_string()).unwrap();
            (301, format!("{moved_to}/System/Info/Public"))
        });
        let http = Arc::new(crate::http_client());

        let login = login(http, &server, "mahi", "fake-password", "dev");
        let error = futures::executor::block_on(login).unwrap_err();

        assert!(error.contains("password was not sent"), "{error}");
        let requests: Vec<String> = seen.try_iter().collect();
        assert_eq!(requests, ["GET /System/Info/Public HTTP/1.1"]);
    }

    #[test]
    fn login_paths() {
        let http = Arc::new(gpui_kit_native_http::ReqwestClient::new());
        let server = fake_server();
        let run_as = |server: &str, user: &str, pw: &str| {
            futures::executor::block_on(login(http.clone(), server, user, pw, "dev"))
        };
        let run = |server: &str, pw: &str| run_as(server, "mahi", pw);

        let session = run(&server, "right").unwrap();
        assert_eq!(
            session.server,
            format!("http://{}", server.trim_end_matches('/'))
        );
        assert_eq!(
            (
                session.user_id.as_str(),
                session.user_name.as_str(),
                session.token.as_str()
            ),
            ("u1", "mahi", "tok")
        );

        assert!(
            run_as(&server, "guest", "").is_ok(),
            "passwordless user signs in"
        );
        assert_eq!(
            run(&server, "wrong").unwrap_err(),
            "Incorrect username or password."
        );
        assert!(
            run("127.0.0.1:1", "right")
                .unwrap_err()
                .starts_with("Cannot reach server")
        );
        assert!(
            run("", "right")
                .unwrap_err()
                .starts_with("Enter a server URL")
        );
    }

    #[test]
    fn each_sign_in_failure_has_its_own_message() {
        use futures::executor::block_on;
        let http = Arc::new(gpui_kit_native_http::ReqwestClient::new());
        // answers every request with the status in its path's first segment
        let answering = |status: u16, body: &'static str| {
            scripted_server(move |request| {
                if request.head.starts_with("GET /System/Info/Public") {
                    (200, r#"{"Version":"10.10.0"}"#.into())
                } else {
                    (status, body.into())
                }
            })
        };
        let gone = "http://127.0.0.1:1";
        let messages = |server: &str| {
            [
                block_on(login(http.clone(), server, "mahi", "pw", "dev")).err(),
                block_on(quick_connect_initiate(http.clone(), server, "dev")).err(),
                block_on(quick_connect_poll(http.clone(), server, "s")).err(),
                block_on(quick_connect_login(http.clone(), server, "s", "dev")).err(),
            ]
            .map(Option::unwrap)
        };

        assert_eq!(
            messages(&answering(500, "")),
            [
                "Sign in failed (HTTP 500).",
                "Quick Connect failed (HTTP 500).",
                "Quick Connect failed (HTTP 500).",
                "Quick Connect sign-in failed (HTTP 500).",
            ]
        );
        assert_eq!(
            messages(&answering(401, "")),
            [
                "Incorrect username or password.",
                "Quick Connect is turned off on this server.",
                "Quick Connect failed (HTTP 401).",
                "Quick Connect sign-in failed (HTTP 401).",
            ]
        );
        assert_eq!(
            messages(&answering(404, ""))[2],
            "Quick Connect code expired."
        );
        assert_eq!(
            messages(&answering(200, "not json")),
            [
                "Sign in failed: unexpected response from server.",
                "Quick Connect failed: unexpected response from server.",
                "Quick Connect failed: unexpected response from server.",
                "Quick Connect failed: unexpected response from server.",
            ]
        );
        assert_eq!(
            messages(gone),
            [
                format!("Cannot reach server at {gone}."),
                format!("Cannot reach server at {gone}."),
                "Cannot reach server.".into(),
                "Cannot reach server.".into(),
            ]
        );
    }

    #[test]
    fn only_an_address_paths_can_follow_is_asked() {
        for good in [
            "192.168.1.5:8096",
            "[::1]:8096",
            "https://example.com/jellyfin/",
            "HTTP://jf.local",
        ] {
            assert!(super::server_url(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "ftp://example.com",
            "https://me:hunter2@example.com",
            "http://example.com/web/index.html#!/login",
            "http://example.com?api_key=hunter2",
            "http://",
            "two words",
        ] {
            let error = super::server_url(bad).unwrap_err();
            assert!(!error.contains("hunter2"), "{error}");
        }
    }
}
