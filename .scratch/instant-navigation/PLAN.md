# Instant navigation

Moving between screens (Home → Settings → Home, Home → a Movie → Back, closing the Player) reloads data and images that have not changed. The goal: every screen shows what it already has at once, and data reloads only when the server says something changed.

Each ticket in `issues/` is one self-contained change. Work one ticket per session, in the order below. Every ticket leaves the app working; none depends on a later one.

## Why it is slow today (the evidence)

1. **Images are freed when a page is hidden.** Home, Search and the Movies/Series grids wrap their images in `image_cache(lru_images("<id>", N))` (`src/components/image_cache.rs`). The cache lives in GPUI *element state*, which GPUI drops for any element not drawn in a frame. Opening Settings stops drawing Home, so the cache entity is released, its `on_release` calls `cx.drop_image` on every image, and coming back re-downloads and re-decodes all of them over HTTP. There is no disk or HTTP cache underneath.
2. **Going back always refetches.** `Nav::Back` and `close_player` in `src/app.rs` call `Main::refresh_visible`, which reloads the visible tab (or the top detail page) every time.
3. **Tab visits refetch on a timer.** `refresh_if_stale` in `src/home.rs` and `src/library.rs` reloads when the data is older than 60 s (`FRESH_FOR`), whether or not anything changed.
4. **Detail pages always start from nothing.** `open_movie` / `open_series` build a new `MovieView` / `SeriesView` each time, which fetches everything again.
5. **The app has no way to hear about changes**, so 2–4 are the only way it stays correct. Jellyfin pushes changes over a WebSocket; tbis does not listen yet.

## The design

- Pages keep their images (ticket 01) and detail pages are reused (ticket 04).
- A WebSocket to the server (tickets 02, 03) delivers `UserDataChanged` (watched, favorite, resume position after playback stops) and `LibraryChanged` (items added, removed, updated).
- Those events update exactly the data they concern (tickets 05, 06).
- Once events are flowing, the reload-on-navigation and the 60 s timer go away (ticket 07). **While the socket is down, the app keeps today's behaviour**, so a server behind a proxy that blocks WebSockets still works.

## How to work a ticket

1. Read `AGENTS.md` and `CONTEXT.md`, then the ticket, then every file under its **Read first**.
2. Make only the change the ticket describes. Anchors are function names, because line numbers drift; find them with `rg -n "fn name" src`.
3. Run the ticket's **Check**. Unless the ticket says otherwise, the check is the **gate**:

   ```sh
   cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
   ```

   The gate must end with `test result: ok` and no warnings.
4. Tick the ticket's boxes, set its **Status** to `done` (add `runtime unverified` when nobody watched it run), update the table below, and stop. Leave committing to the owner.

House rules that apply to every ticket:

- UI is built from `src/components/`; colors, sizes and gaps come from `src/design.rs` (see `AGENTS.md`). None of these tickets should need new UI.
- Fix the code, never the tests. A failing gate means the change is wrong.
- Use only APIs you have read in this repo or in `~/.cargo/registry/src/*/` (GPUI is `gpui-pre-0.3.15`; check `Cargo.lock` for other versions). Never guess a signature: open the source.
- When a ticket's instructions do not match the code you find, stop and write what differs under the ticket's Status instead of guessing.
- Runtime checks need a real Jellyfin server. Follow the build-freshness rule in `AGENTS.md` (look for `Compiling tbis`) before trusting what you see.

## Model guide

| Label | Meaning |
| --- | --- |
| `haiku` | Steps are exact; follow them. |
| `sonnet` | Needs reading and some judgement inside one or two files. |

## Order

| # | Ticket | Model | Blocked by | Status |
| --- | --- | --- | --- | --- |
| 01 | Page images survive navigation | haiku | — | done (runtime unverified) |
| 02 | Jellyfin socket: message types and parsing | haiku | — | done |
| 03 | Jellyfin socket: connect, keep alive, reconnect | sonnet | 02 | done (runtime unverified) |
| 04 | Reopening a detail page reuses it | haiku | — | done (runtime unverified) |
| 05 | Apply `UserDataChanged` | haiku | 03, 04 | done (runtime unverified) |
| 06 | Apply `LibraryChanged` and reconnects | haiku | 05 | done (runtime unverified) |
| 07 | Stop reloading on navigation while live | haiku | 06 | done (runtime unverified) |

## Facts worth knowing before you start

Jellyfin server facts below were read from `jellyfin/jellyfin` `master` source (May 2026). Re-check them if the server you test against is older than 10.9.

- **Endpoint:** any WebSocket upgrade is handled (`Jellyfin.Server/Startup.cs`: `UseWebSockets(); UseWebSocketHandler();`); clients use `/socket`. The base is the server URL with `http` → `ws`, `https` → `wss`, keeping any path prefix (e.g. `https://host/jellyfin/socket`).
- **Auth:** the upgrade request is authenticated like any request (`WebSocketManager.WebSocketRequestHandler` → `_authService.Authenticate`). Send the same `Authorization: MediaBrowser ... Token="..."` header that `Api::auth_header()` builds. Do **not** use the `api_key` query parameter: 10.11 disables it by default (`EnableLegacyAuthorization = false`). The header also carries the device id, which is how the server ties the socket to this session.
- **Envelope:** every message is JSON text, PascalCase: `{"MessageType": "<name>", "Data": <payload>, "MessageId": "<guid>"}`.
- **Keep-alive:** right after connecting, the server sends `{"MessageType":"ForceKeepAlive","Data":60}` (seconds). The server drops a socket it has not heard a keep-alive from within that time. The client sends `{"MessageType":"KeepAlive"}` every `Data / 2` seconds; the server answers with a `KeepAlive` message, which the client ignores.
- **`UserDataChanged`:** `Data` is `{"UserId": "<guid>", "UserDataList": [UserItemDataDto...]}`. Each entry has `ItemId` plus the fields tbis's `UserData` struct already reads (`Played`, `PlaybackPositionTicks`, `PlayedPercentage`, `IsFavorite`, `PlayCount`, `LastPlayedDate`). Sent ~0.5 s after a change, batched. Includes the changed item **and its direct parent** (an Episode's Season, not its Series). **Not** sent for periodic playback-progress saves; it **is** sent when playback stops and for watched/favorite toggles, including this app's own.
- **`LibraryChanged`:** `Data` is `LibraryUpdateInfo`: string arrays `FoldersAddedTo`, `FoldersRemovedFrom`, `ItemsAdded`, `ItemsRemoved`, `ItemsUpdated`, `CollectionFolders`. Batched by the server; a library scan sends several.
- **Guid format:** Jellyfin writes Guids as 32 lowercase hex digits with no dashes (`JsonGuidConverter`, format `"N"`), which is what `Item::id` already holds. The `LibraryChanged` string arrays are not proven to use the same format, so normalise every incoming id with `normalize_id` (ticket 02) before comparing.
- **TLS:** tbis's HTTP client uses rustls with the config from `http_client_tls::tls_config()` (crate `gpui-pre-http-client-tls`, lib name `http_client_tls`). Reuse it for `wss://` so both trust the same certificates.
- **Runtime:** `reqwest_client::runtime()` (crate `gpui-pre-reqwest-client`) is a Tokio runtime already running in the app. The socket runs on it; GPUI's executor is not Tokio.
- **GPUI image caches:** `impl<T: ImageCache> ImageCacheProvider for Entity<T>` exists in `gpui-pre-0.3.15/src/elements/image_cache.rs`, so an entity the view owns can be passed to `image_cache(...)`.

## Not planned

- A disk cache for images (would make the first load after launch faster). Separate decision.
- Showing a detail page's own toggle on Home/Library before the server echoes it: the `UserDataChanged` echo arrives in about half a second, which ticket 05 applies.
