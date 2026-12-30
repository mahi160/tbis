//! Jellyfin's WebSocket: change notifications pushed by the server (see .scratch/instant-navigation/PLAN.md).

use std::{sync::Arc, time::Duration};

use futures::{SinkExt as _, StreamExt as _, channel::mpsc::UnboundedSender};
use serde::Deserialize;
use tokio::net::TcpStream;
use tokio_tungstenite::{
    Connector, MaybeTlsStream, WebSocketStream, connect_async_tls_with_config,
    tungstenite::{Message, client::IntoClientRequest, http::HeaderValue},
};

use super::{Api, UserData, UserDataChange, normalize_id};

/// What the app hears from the server's socket.
#[derive(Clone, Debug, PartialEq)]
pub enum ServerEvent {
    /// Socket open; events may have been missed before it.
    Connected,
    /// Socket lost; the app falls back to reloading on navigation until `Connected`.
    Disconnected,
    /// Watched, favorite or resume state changed for these items.
    UserDataChanged(Vec<UserDataChange>),
    /// Items or folders were added, removed or updated.
    LibraryChanged(LibraryChange),
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LibraryChange {
    /// Every id the message names (items, folders, collection folders), normalised.
    pub ids: Vec<String>,
}

/// One parsed text frame.
#[derive(Debug, PartialEq)]
pub(super) enum Incoming {
    /// The server's keep-alive window in seconds; send `KeepAlive` every half of it.
    ForceKeepAlive(u64),
    Event(ServerEvent),
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Envelope {
    message_type: String,
    #[serde(default)]
    data: serde_json::Value,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserDataInfo {
    #[serde(default)]
    user_data_list: Vec<UserDataEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserDataEntry {
    item_id: String,
    #[serde(flatten)]
    data: UserData,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct LibraryUpdate {
    #[serde(default)]
    folders_added_to: Vec<String>,
    #[serde(default)]
    folders_removed_from: Vec<String>,
    #[serde(default)]
    items_added: Vec<String>,
    #[serde(default)]
    items_removed: Vec<String>,
    #[serde(default)]
    items_updated: Vec<String>,
    #[serde(default)]
    collection_folders: Vec<String>,
}

pub(super) fn parse(text: &str) -> Option<Incoming> {
    let envelope: Envelope = serde_json::from_str(text).ok()?;
    match envelope.message_type.as_str() {
        "ForceKeepAlive" => envelope.data.as_u64().map(Incoming::ForceKeepAlive),
        "UserDataChanged" => {
            let info: UserDataInfo = serde_json::from_value(envelope.data).ok()?;
            if info.user_data_list.is_empty() {
                return None;
            }
            let changes = info
                .user_data_list
                .into_iter()
                .map(|entry| UserDataChange {
                    item_id: normalize_id(&entry.item_id),
                    data: entry.data,
                })
                .collect();
            Some(Incoming::Event(ServerEvent::UserDataChanged(changes)))
        }
        "LibraryChanged" => {
            let update: LibraryUpdate = serde_json::from_value(envelope.data).ok()?;
            let mut ids: Vec<_> = update
                .folders_added_to
                .into_iter()
                .chain(update.folders_removed_from)
                .chain(update.items_added)
                .chain(update.items_removed)
                .chain(update.items_updated)
                .chain(update.collection_folders)
                .map(|id| normalize_id(&id))
                .collect();
            ids.sort();
            ids.dedup();
            if ids.is_empty() {
                return None;
            }
            Some(Incoming::Event(ServerEvent::LibraryChanged(
                LibraryChange { ids },
            )))
        }
        _ => None,
    }
}

/// `http(s)://host[/base]` → `ws(s)://host[/base]/socket`; None for any other scheme.
fn socket_url(server: &str) -> Option<String> {
    let server = server.trim_end_matches('/');
    let (scheme, rest) = server.split_once("://")?;
    // the address keeps the case it was typed in at sign-in
    let socket = if scheme.eq_ignore_ascii_case("https") {
        "wss"
    } else if scheme.eq_ignore_ascii_case("http") {
        "ws"
    } else {
        return None;
    };
    Some(format!("{socket}://{rest}/socket"))
}

/// Keeps the socket task running; dropping it (sign-out, session expiry) stops it.
pub struct Listener(tokio::task::AbortHandle);

impl Drop for Listener {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Starts listening on `api`'s server; events arrive on `events` until the Listener drops.
pub fn listen(api: &Api, events: UnboundedSender<ServerEvent>) -> Listener {
    let (server, auth) = (api.server.clone(), api.auth_header());
    let task = crate::http::runtime().spawn(run(server, auth, events));
    Listener(task.abort_handle())
}

async fn run(server: String, auth: String, events: UnboundedSender<ServerEvent>) {
    let Some(url) = socket_url(&server) else {
        crate::log::write("server socket: unsupported server scheme");
        return;
    };
    let Ok(auth) = HeaderValue::from_str(&auth) else {
        crate::log::write("server socket: invalid authentication header");
        return;
    };
    let connector = match crate::http::tls_config() {
        Ok(config) => Connector::Rustls(Arc::new(config)),
        Err(error) => {
            crate::log::write(&format!("server socket: no TLS verifier: {error}"));
            return;
        }
    };
    let mut failed = false;
    let mut backoff = Duration::from_secs(1);
    loop {
        let Ok(mut request) = url.as_str().into_client_request() else {
            crate::log::write("server socket: invalid request");
            return;
        };
        request.headers_mut().insert("Authorization", auth.clone());
        let connection = tokio::time::timeout(
            Duration::from_secs(30),
            connect_async_tls_with_config(request, None, false, Some(connector.clone())),
        )
        .await;
        match connection {
            Ok(Ok((socket, _response))) => {
                if events.unbounded_send(ServerEvent::Connected).is_err() {
                    return;
                }
                failed = false;
                backoff = Duration::from_secs(1);
                crate::log::write("server socket connected");
                let reason = session(socket, &events).await;
                if events.unbounded_send(ServerEvent::Disconnected).is_err() {
                    return;
                }
                crate::log::write(&format!("server socket lost: {reason}"));
            }
            failure => {
                if !failed {
                    let reason = match failure {
                        Err(_) => "handshake timed out",
                        _ => "handshake failed",
                    };
                    crate::log::write(&format!("server socket: could not connect: {reason}"));
                    failed = true;
                }
            }
        }
        if events.is_closed() {
            return;
        }
        tokio::time::sleep(backoff).await;
        backoff = (backoff * 2).min(Duration::from_secs(60));
    }
}

async fn session(
    socket: WebSocketStream<MaybeTlsStream<TcpStream>>,
    events: &UnboundedSender<ServerEvent>,
) -> String {
    let (mut sink, mut stream) = socket.split();
    let mut keep_alive = tokio::time::interval(Duration::from_secs(30));
    keep_alive.tick().await;
    let mut awaiting_reply = false;
    loop {
        tokio::select! {
            frame = stream.next() => {
                awaiting_reply = false;
                match frame {
                None => return "stream ended".into(),
                Some(Err(_)) => return "read failed".into(),
                Some(Ok(Message::Close(_))) => return "closed by server".into(),
                Some(Ok(Message::Text(text))) => match parse(text.as_str()) {
                    Some(Incoming::ForceKeepAlive(secs)) => {
                        let every = Duration::from_secs((secs / 2).clamp(5, u64::from(u32::MAX)));
                        keep_alive = tokio::time::interval(every);
                        keep_alive.tick().await;
                    }
                    Some(Incoming::Event(event)) => {
                        if events.unbounded_send(event).is_err() {
                            return "app closed".into();
                        }
                    }
                    None => {}
                },
                Some(Ok(_)) => {}
                }
            }
            _ = keep_alive.tick() => {
                if awaiting_reply {
                    return "keep-alive reply timed out".into();
                }
                let send = sink.send(Message::text(r#"{"MessageType":"KeepAlive"}"#));
                if !matches!(tokio::time::timeout(Duration::from_secs(5), send).await, Ok(Ok(()))) {
                    return "keep-alive send failed".into();
                }
                awaiting_reply = true;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn force_keep_alive_reads_seconds() {
        assert_eq!(
            parse(
                &json!({"MessageType": "ForceKeepAlive", "Data": 60, "MessageId": "x"}).to_string()
            ),
            Some(Incoming::ForceKeepAlive(60))
        );
    }

    #[test]
    fn user_data_changed_reads_each_item() {
        let text = json!({
            "MessageType": "UserDataChanged",
            "Data": {"UserId": "u", "UserDataList": [{
                "ItemId": "AB-CD", "Played": true, "PlaybackPositionTicks": 0,
                "IsFavorite": true, "PlayCount": 1, "Key": "k"
            }]}
        })
        .to_string();
        let Some(Incoming::Event(ServerEvent::UserDataChanged(changes))) = parse(&text) else {
            panic!("expected user data changes");
        };
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].item_id, "abcd");
        assert!(changes[0].data.played);
        assert!(changes[0].data.is_favorite);
        assert_eq!(changes[0].data.play_count, 1);
    }

    #[test]
    fn library_changed_merges_and_normalises_ids() {
        let text = json!({
            "MessageType": "LibraryChanged",
            "Data": {"ItemsAdded": ["A1"], "ItemsUpdated": ["a1", "B2"], "FoldersAddedTo": ["F-3"]}
        })
        .to_string();
        assert_eq!(
            parse(&text),
            Some(Incoming::Event(ServerEvent::LibraryChanged(
                LibraryChange {
                    ids: vec!["a1".into(), "b2".into(), "f3".into()],
                }
            )))
        );
    }

    #[test]
    fn ignored_messages_parse_to_none() {
        let messages = [
            json!({"MessageType": "KeepAlive"}).to_string(),
            json!({"MessageType": "Sessions", "Data": []}).to_string(),
            "not json".into(),
            json!({"MessageType": "UserDataChanged", "Data": {"UserDataList": []}}).to_string(),
            json!({"MessageType": "LibraryChanged", "Data": {}}).to_string(),
            json!({"MessageType": "ForceKeepAlive"}).to_string(),
            json!({"MessageType": "ForceKeepAlive", "Data": "60"}).to_string(),
        ];
        for message in messages {
            assert_eq!(parse(&message), None);
        }
    }

    #[test]
    fn socket_url_swaps_scheme_and_keeps_base() {
        for (server, expected) in [
            ("https://a.b", Some("wss://a.b/socket")),
            ("http://1.2.3.4:8096/", Some("ws://1.2.3.4:8096/socket")),
            ("https://a.b/jellyfin", Some("wss://a.b/jellyfin/socket")),
            ("ftp://a", None),
        ] {
            assert_eq!(socket_url(server).as_deref(), expected);
        }
    }

    #[test]
    fn socket_url_ignores_the_case_of_the_scheme() {
        for (server, expected) in [
            ("HTTPS://Host.example", "wss://Host.example/socket"),
            ("Http://a.b:8096/Base", "ws://a.b:8096/Base/socket"),
        ] {
            assert_eq!(socket_url(server).as_deref(), Some(expected));
        }
    }
}
