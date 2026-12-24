# Phase 3 gate (ticket 34), 2026-12-23

**Decision: PASS with exceptions (owner, 2026-12-23).** 21–33 and 34 pass on macOS arm64. Offered HOLD for missing native evidence, the owner chose to accept the gaps as documented exceptions, then asked the verifier to run the native checks itself. What it could run is below; what remains is under [Exceptions](#exceptions-and-open-risks).

## Revision and host

- HEAD `ffca878f6408d4a72242530cd47993a31fc7ea54` plus the uncommitted tree, which holds Phase 2 and Phase 3 work.
  - At start: `git diff HEAD` SHA-256 `2862ab526eed1ad2…` (27 files, +1279/−340).
  - Final: `b04b735c550d3cb8…`, plus untracked `src/player/report.rs` `79ec5bc6587041…` and `src/player/scrub.rs`.
  - Final release binary `1a6e5cb4b4efea2a…`; it holds no harness strings.
- macOS 27.2.1, arm64, rustc 1.100.1, `PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig"`.

## Commands

The first pass, on the unmodified tree, passed with no fixes: 107 tests. Final tree:

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check`; `git diff --check` | pass |
| `cargo clippy --all-targets --locked -- -D warnings` | pass |
| `cargo clippy --release --all-targets --locked -- -D warnings` | pass |
| `cargo test --release --locked` | 113 passed, 0 failed |
| `cargo build --release --locked` | pass |

Warnings: unused manifest dependency `zip`; future-incompatibility notice for `block v0.1.6`.

## Changes made by the gate

| Change | Where | Owner |
| --- | --- | --- |
| Fix: the PiP placeholder notice drew over the error panel. It now hides while an error shows (verified by screenshot; no automated test) | `src/player/controls.rs` | 29 |
| Extracted `drain` and `owed` for tests, no behavior change | `src/player/report.rs`, `src/player/playback.rs` | 24, 27 |
| Test: only superseded progress of the same load is dropped | `report.rs` | 28 |
| Test: a slow, failing server keeps load order and strands nothing | `report.rs` | 27 |
| Test: a load owes Stopped or its encoder, and watched only when finished | `playback.rs` | 24, 26 |
| Tests: each negotiated route; unusable routes fail before any report; the playing source is the one described and reported | `src/jellyfin/api.rs` (helpers in `jellyfin/mod.rs`) | 21–23 |

## Evidence

Three kinds, kept apart:

- **Unit (simulated):** the tests above against a scripted in-process server.
- **Controlled server:** the release app under a disposable `HOME`, a local fake Jellyfin and generated media. Playback, windows and requests are real; the server is simulated. Input was synthetic (keys, clicks, media keys).
- **Real server:** the owner's Jellyfin 12.2.0, a non-admin test account, one film, through a loopback pass-through that logged requests without tokens.

### Controlled server

- **Routes and sources (21–23):** direct, DirectStream and Transcode opened and reported as such. No URL under a cap: "Server can't stream this item under the bitrate cap". Missing PlaySessionId: readable error. A non-first source played, and Retry and a cap change kept it.
- **Termination and ordering (24, 25, 27, 28):** one Stopped for Back, double-click Back, the red button and cmd-Q (playing, paused, in PiP, after a normal close, right after the end); exit in 0.44–0.79 s. Old Stopped preceded new Start, including with delayed responses; waiting Progress coalesced. Report 500s were logged without tokens and did not block later messages.
- **Buffering cancellation (26):** Back, quality change (twice in a row) and cmd-Q released each encoder once, with no Sessions reports. A failed load released its encoder when left. Direct Play sent no `DELETE`.
- **Interruption and completion (29):** cut direct stream and failing HLS segments showed "The stream ended early", no PlayedItems, no autoplay; Retry resumed. A recovering drop completed normally. Seek past the end, natural end, Up Next with Enter, and Skip Credits followed by an immediate quit reported watched once.
- **PiP (30–32):** auto-skip on and off, intro and credits, Up Next cancelled; previous, next, play/pause, back and Retry in PiP; 401 in PiP and in fullscreen restored sign-in, and later playback, PiP and close worked; cmd-W in PiP returns the video without stopping.
- **Media keys:** play/pause, next and previous, in the window and in PiP.
- **Sleep inhibitor (33):** held while playing visible, in PiP and minimised; released on pause with the main window visible. See risk 3.
- **Owner loss (32):** a temporary env-gated harness (since removed) called `performClose` on the PiP window, with a live and with a dropped Player. Both closed correctly. This is not a physical click.

### Real server

- Capped load still buffering: the server's job advanced (progress rose at each sample, about 400 fps). Back, and separately cmd-Q, sent `DELETE` (204) and the job left the session. No Sessions reports.
- One earlier run still listed a bitrate after the `DELETE`, with no progress sampling; not seen in the two sampled runs.
- Started transcode: Start, Progress, Stopped, `DELETE`; position, pause state and stored resume agreed with the app.
- Direct play: resume, PiP, quit from PiP; the server stored the Stopped position.
- The account's resume list and played count were restored; the film used keeps a `LastPlayedDate`. The test token was signed out.

### Linux, player library only

`ubuntu:24.04` (aarch64) mpv 0.37.0 command line against the fake server: a cut direct stream and failing HLS segments logged `[ffmpeg]` warnings, which ticket 29's filter matches; intact streams logged none. The app was not built or run on Linux.

## Exceptions and open risks

| # | Open item | Owner |
| --- | --- | --- |
| 1 | **Not run:** Windows, and Linux/Flatpak in the app. Phase 3 code was neither built nor linted for either; Flatpak's own mpv build was not probed for ticket 29 | Release owner with native testers; before ticket 99 |
| 2 | **Pre-existing (by code, same at HEAD):** the app aborts at launch when `config.json` fails to load (seen with `"home_layout":"Classic"`): `AppView::new` pushes a notification before the window's root exists | Repository owner; follow-up to ticket 19. Not yet ticketed |
| 3 | **Pre-existing (by code):** pausing from PiP with the main window minimised keeps both "Playing video" assertions until it is restored; the sync runs in `render` (inferred cause) | Repository owner; not yet ticketed |
| 4 | **Pre-existing (by code):** Progress without `IsPaused` keeps going while the interrupted-stream error shows | Ticket 29 follow-up |
| 5 | With reporting unresponsive at quit, the app exits after about 1 s; the encoder `DELETE` is never sent. The server's kill timer is the presumed backstop (not verified) | Ticket 25 |
| 6 | PiP shows no playback errors; the user learns of one in the main window | Ticket 33's future experiment |
| 7 | Physical native close of an ownerless PiP, and unknown-duration completion, have no direct evidence (harness and inspection respectively) | Tickets 32, 29 |
| 8 | Seen once, not reproduced in three tries: a paused Progress after PiP return followed by `S` with auto-skip off | Ticket 30 |

## Incident

Before a guard was added, synthetic clicks meant for the test app fell inside the bounds of the owner's installed tbis PiP window, and that window was screenshotted once (image deleted). Its data was not touched otherwise.
