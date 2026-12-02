# 03 — Jellyfin socket: connect, keep alive, reconnect

**What to build:** Open a WebSocket to the signed-in server, keep it alive, reconnect with backoff when it drops, and deliver `ServerEvent`s (ticket 02) to `AppView` on the UI thread. `Main` records whether the socket is up in a new `live` flag. This ticket only connects and records `live`; it does not act on events yet (tickets 05–07 do), so the app looks the same.

**Model:** sonnet

**Blocked by:** 02.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. `cargo tree -i rustls` shows only rustls 0.23.46. Real-server authentication, reconnect, sign-out, and keep-alive were not exercised.

**Read first:** `PLAN.md` → "Facts worth knowing" (endpoint, auth, keep-alive, TLS, runtime), `src/jellyfin/socket.rs` (ticket 02), `src/jellyfin/api.rs` (`struct Api`, `fn auth_header`; `server` is `pub(super)`, so code in `src/jellyfin/` can read it), `src/main.rs` (`TimedHttpClient`, `TimedBody`: how the app already uses `reqwest_client::runtime()`), `src/app.rs` (`struct Main`, `fn main_screen`, the `_expired` task: the pattern to copy for receiving on the UI thread), `src/log.rs` (`write`, and the `SENSITIVE` list: a line containing `://` or `token` is redacted, so never log the URL or header). Then, after step 1 has downloaded them, read `~/.cargo/registry/src/*/tokio-tungstenite-0.30.0/src/lib.rs` and `src/connect.rs` (`connect_async_tls_with_config`, `Connector`) and `~/.cargo/registry/src/*/tungstenite-0.30.0/src/protocol/message.rs` (`Message`, how to get a `&str` from `Message::Text`). Use the signatures you read there, not the sketch below, when they differ.

## Steps

1. **Dependencies.** In `Cargo.toml` `[dependencies]`, alphabetically:

   ```toml
   # TLS config shared with the HTTP client, for wss:// (src/jellyfin/socket.rs)
   gpui-pre-http-client-tls = "=0.3.15"
   # the socket runs on reqwest_client's Tokio runtime
   tokio = { version = "1", features = ["macros", "rt", "time"] }
   tokio-tungstenite = { version = "0.30", default-features = false, features = ["connect", "rustls-tls-webpki-roots"] }
   ```

   `gpui-pre-http-client-tls` must match the version of `gpui-pre-reqwest-client` in `Cargo.lock` (0.3.15 today). Its library name is `http_client_tls`. Run `cargo fetch`, then `cargo tree -i rustls` and confirm there is still exactly one `rustls 0.23.x`; if a second version appears, stop and record it.

2. **URL helper** in `src/jellyfin/socket.rs`:

   ```rust
   /// `http(s)://host[/base]` → `ws(s)://host[/base]/socket`; None for any other scheme.
   fn socket_url(server: &str) -> Option<String>
   ```

   Trim a trailing `/` first. Test it (`socket_url_swaps_scheme_and_keeps_base`): `https://a.b` → `wss://a.b/socket`, `http://1.2.3.4:8096/` → `ws://1.2.3.4:8096/socket`, `https://a.b/jellyfin` → `wss://a.b/jellyfin/socket`, `ftp://a` → `None`.

3. **Listener handle**, in `socket.rs`:

   ```rust
   /// Keeps the socket task running; dropping it (sign-out, session expiry) stops it.
   pub struct Listener(tokio::task::AbortHandle);

   impl Drop for Listener {
       fn drop(&mut self) {
           self.0.abort();
       }
   }

   /// Starts listening on `api`'s server; events arrive on `events` until the Listener drops.
   pub fn listen(api: &Api, events: futures::channel::mpsc::UnboundedSender<ServerEvent>) -> Listener {
       let (server, auth) = (api.server.clone(), api.auth_header());
       let task = reqwest_client::runtime().spawn(run(server, auth, events));
       Listener(task.abort_handle())
   }
   ```

   `reqwest_client` is the `gpui-pre-reqwest-client` crate, already a dependency (see `src/main.rs`). Re-export `Listener` and `listen` from `src/jellyfin/mod.rs`.

4. **The loop** (`async fn run(server: String, auth: String, events: UnboundedSender<ServerEvent>)`):
   - `let Some(url) = socket_url(&server) else { log; return };`.
   - `let mut connected_before = false; let mut backoff = Duration::from_secs(1);`
   - `loop`:
     1. Build the request: `let mut request = url.as_str().into_client_request()?` (trait `tungstenite::client::IntoClientRequest`), then `request.headers_mut().insert("Authorization", HeaderValue::from_str(&auth)?)`. A failure here is permanent: log and `return`.
     2. Connect: `connect_async_tls_with_config(request, None, false, Some(Connector::Rustls(Arc::new(http_client_tls::tls_config()))))`. On `Err(err)`: log `server socket: could not connect: {err}` only when `!connected_before` or on the first failure after a drop (don't log every retry), then go to step 5.
     3. On `Ok((socket, _response))`: send `ServerEvent::Connected { reconnected: connected_before }`; set `connected_before = true`; reset `backoff` to 1 s; log `server socket connected`. Then run the session (below) until it ends. Send `ServerEvent::Disconnected`; log `server socket lost: {reason}`.
     4. If `events.is_closed()` (the app side is gone), `return`.
     5. `tokio::time::sleep(backoff).await; backoff = (backoff * 2).min(Duration::from_secs(60));`
   - **Session** (a helper `async fn session(socket, events) -> String` returning why it ended):
     - Split with `let (mut sink, mut stream) = socket.split();` (`futures::StreamExt`).
     - `let mut every = Duration::from_secs(30);` and `let mut keep_alive = tokio::time::interval(every);` with `keep_alive.tick().await` once so the first real tick is a full period away.
     - `loop { tokio::select! { frame = stream.next() => ..., _ = keep_alive.tick() => ... } }`:
       - tick → `sink.send(Message::text(r#"{"MessageType":"KeepAlive"}"#)).await`; an error ends the session.
       - `None` or `Some(Err(_))` → end the session with the error text.
       - `Some(Ok(Message::Text(text)))` → `match parse(text.as_str())`:
         - `Some(Incoming::ForceKeepAlive(secs))` → `every = Duration::from_secs((secs / 2).max(5)); keep_alive = tokio::time::interval(every); keep_alive.tick().await;`
         - `Some(Incoming::Event(event))` → `if events.unbounded_send(event).is_err() { return "app closed".into() }`
         - `None` → ignore.
       - `Some(Ok(Message::Close(_)))` → end the session (`"closed by server"`).
       - other frames (Ping/Pong/Binary) → ignore; tungstenite answers pings itself.
   - Remove the `#![allow(dead_code)]` that ticket 02 may have added.

5. **UI side**, `src/app.rs`:
   1. Add to `struct Main`:

      ```rust
      /// Server socket up: changes arrive as events, so navigation need not reload.
      live: bool,
      /// Server socket task; dropped with Main.
      _socket: jellyfin::Listener,
      /// Receives server events on the UI thread.
      _server_events: Task<()>,
      ```

      (Use the import style `app.rs` already uses for `crate::jellyfin` items.)
   2. In `fn main_screen`, after `api` is built:

      ```rust
      let (events_tx, mut events_rx) = futures::channel::mpsc::unbounded();
      let _socket = jellyfin::listen(&api, events_tx);
      let _server_events = cx.spawn_in(window, async move |this, cx| {
          while let Some(event) = futures::StreamExt::next(&mut events_rx).await {
              if this
                  .update_in(cx, |this, window, cx| this.on_server_event(event, window, cx))
                  .is_err()
              {
                  break;
              }
          }
      });
      ```

      and set `live: false, _socket, _server_events` in the `Main { ... }` literal.
   3. Add to `impl AppView`:

      ```rust
      /// Server push: tracks whether the socket is up; tickets 05–06 apply the changes.
      fn on_server_event(&mut self, event: ServerEvent, _window: &mut Window, cx: &mut Context<Self>) {
          let Screen::Main(main) = &mut self.screen else {
              return;
          };
          match event {
              ServerEvent::Connected { .. } => main.live = true,
              ServerEvent::Disconnected => main.live = false,
              ServerEvent::UserDataChanged(_) | ServerEvent::LibraryChanged(_) => {}
          }
          cx.notify();
      }
      ```

## Done when

- [x] `cargo tree -i rustls` shows one `rustls 0.23.x`
- [x] `socket_url` test passes
- [ ] Signed in to a real server, the log shows `server socket connected` within a second of Home appearing
- [ ] Marking an item watched in Jellyfin's web UI produces a `UserDataChanged` (check with a temporary `crate::log::write(&format!("{event:?}"))` in `on_server_event`; remove it before finishing, and don't commit a log of ids)
- [ ] Stopping the server logs `server socket lost`; starting it again logs `server socket connected` within about a minute
- [ ] Signing out stops the socket (no more reconnect log lines after sign-out)
- [ ] With the socket up for 3 minutes, it does not drop (keep-alive works)

**Check:** the gate in `PLAN.md`, then the runtime list above. Record in Status anything you could not run.
