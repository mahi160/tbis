use std::sync::Arc;

use anyhow::Result;
use gpui_kit::http_client::{
    AsyncBody, HttpClient, HttpRequestExt as _, Method, RedirectPolicy, Request, Url,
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
    let server = normalize_server(server_input);
    Url::parse(&server)?;
    let request = Request::builder()
        .uri(format!("{server}/Users/Public"))
        .body(AsyncBody::empty())?;
    read_json(send(&http, request).await?).await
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
    let server = normalize_server(server_input);
    if Url::parse(&server).is_err() {
        return Err(format!("Invalid server URL: {server}"));
    }

    let unreachable = |_| format!("Cannot reach server at {server}.");
    let not_jellyfin = || format!("No Jellyfin server found at {server}.");

    // a redirect stops here, before the password goes anywhere: an `http` address the
    // server moves to `https` must not receive it in clear text first
    let redirected = || {
        format!(
            "The server redirected sign-in, so your password was not sent. \
             Open {server} in a browser, then enter the address it ends up at, up to /web."
        )
    };
    let request = Request::builder()
        .uri(format!("{server}/System/Info/Public"))
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::empty())
        .map_err(|_| not_jellyfin())?;
    let response = http.send(request).await.map_err(unreachable)?;
    if response.status().is_redirection() {
        return Err(redirected());
    }
    if !response.status().is_success() {
        return Err(not_jellyfin());
    }
    read_json::<PublicSystemInfo>(response)
        .await
        .map_err(|_| not_jellyfin())?;

    let body = serde_json::json!({ "Username": username.trim(), "Pw": password }).to_string();
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{server}/Users/AuthenticateByName"))
        .header("Content-Type", "application/json")
        .header("Authorization", auth_header(device_id, None))
        // a 307/308 would replay the password at whatever address the server names
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::from(body))
        .map_err(|_| not_jellyfin())?;
    let response = http.send(request).await.map_err(unreachable)?;
    let status = response.status();
    if status.is_redirection() {
        return Err(redirected());
    }
    if status.as_u16() == 401 {
        return Err("Incorrect username or password.".into());
    }
    if !status.is_success() {
        return Err(format!("Sign in failed (HTTP {}).", status.as_u16()));
    }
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
    let server = normalize_server(server_input);
    if Url::parse(&server).is_err() {
        return Err(format!("Invalid server URL: {server}"));
    }
    let unreachable = |_| format!("Cannot reach server at {server}.");
    let request = Request::builder()
        .method(Method::POST)
        .uri(format!("{server}/QuickConnect/Initiate"))
        .header("Authorization", auth_header(device_id, None))
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::empty())
        .map_err(|_| "Quick Connect request failed.".to_string())?;
    let response = http.send(request).await.map_err(unreachable)?;
    let status = response.status();
    if status.is_redirection() {
        return Err(quick_connect_redirected(&server));
    }
    if status.as_u16() == 401 {
        return Err("Quick Connect is turned off on this server.".into());
    }
    if !status.is_success() {
        return Err(format!("Quick Connect failed (HTTP {}).", status.as_u16()));
    }
    let result: QuickConnectResult = read_json(response)
        .await
        .map_err(|_| "Quick Connect failed: unexpected response from server.".to_string())?;
    Ok((server, result.secret, result.code))
}

/// Polls once; `Ok(true)` once the user approved it on another device, `Err` once the
/// code expires or the server otherwise rejects it.
pub async fn quick_connect_poll(
    http: Arc<dyn HttpClient>,
    server: &str,
    secret: &str,
) -> Result<bool, String> {
    let request = Request::builder()
        .uri(format!("{server}/QuickConnect/Connect?secret={secret}"))
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::empty())
        .map_err(|_| "Quick Connect request failed.".to_string())?;
    let response = http
        .send(request)
        .await
        .map_err(|_| "Cannot reach server.".to_string())?;
    let status = response.status();
    if status.is_redirection() {
        return Err(quick_connect_redirected(server));
    }
    if status.as_u16() == 404 {
        return Err("Quick Connect code expired.".into());
    }
    if !status.is_success() {
        return Err(format!("Quick Connect failed (HTTP {}).", status.as_u16()));
    }
    let result: QuickConnectResult = read_json(response)
        .await
        .map_err(|_| "Quick Connect failed: unexpected response from server.".to_string())?;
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
        .header("Authorization", auth_header(device_id, None))
        // a 307/308 would replay the secret at whatever address the server names
        .follow_redirects(RedirectPolicy::NoFollow)
        .body(AsyncBody::from(body))
        .map_err(|_| "Quick Connect failed.".to_string())?;
    let response = http
        .send(request)
        .await
        .map_err(|_| "Cannot reach server.".to_string())?;
    let status = response.status();
    if status.is_redirection() {
        return Err(quick_connect_redirected(server));
    }
    if !status.is_success() {
        return Err(format!(
            "Quick Connect sign-in failed (HTTP {}).",
            status.as_u16()
        ));
    }
    let auth: AuthResult = read_json(response)
        .await
        .map_err(|_| "Quick Connect failed: unexpected response from server.".to_string())?;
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
    use crate::jellyfin::tests::{fake_server, scripted_server};
    use gpui_kit::http_client::{AsyncBody, HttpClient as _, Request};
    use std::io::{BufRead as _, BufReader, ErrorKind, Read as _, Write as _};
    use std::net::TcpListener;
    use std::sync::Arc;

    /// Answers the public-info probe and redirects everything else to `target`.
    fn redirecting_server(status: u16, target: String) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let (mut head, mut line, mut length) = (String::new(), String::new(), 0);
                while reader.read_line(&mut line).unwrap() > 2 {
                    if let Some((name, value)) = line.split_once(':')
                        && name.eq_ignore_ascii_case("content-length")
                    {
                        length = value.trim().parse().unwrap();
                    }
                    head.push_str(&line);
                    line.clear();
                }
                reader.read_exact(&mut vec![0; length]).unwrap();
                let response = if head.starts_with("GET /System/Info/Public") {
                    let body = r#"{"Version":"10.10.0"}"#;
                    format!(
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    )
                } else {
                    format!(
                        "HTTP/1.1 {status} Redirect\r\nLocation: {target}/x\r\n\
                         Content-Length: 0\r\nConnection: close\r\n\r\n"
                    )
                };
                reader.get_mut().write_all(response.as_bytes()).unwrap();
            }
        });
        format!("http://{addr}")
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
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let (seen_tx, seen) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut reader = BufReader::new(stream.unwrap());
                let (mut first, mut line) = (String::new(), String::new());
                while reader.read_line(&mut line).unwrap() > 2 {
                    if first.is_empty() {
                        first = line.trim().to_string();
                    }
                    line.clear();
                }
                seen_tx.send(first).unwrap();
                let response = format!(
                    "HTTP/1.1 301 Moved\r\nLocation: {moved_to}/System/Info/Public\r\n\
                     Content-Length: 0\r\nConnection: close\r\n\r\n"
                );
                reader.get_mut().write_all(response.as_bytes()).unwrap();
            }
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
        let http = Arc::new(reqwest_client::ReqwestClient::new());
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
}
