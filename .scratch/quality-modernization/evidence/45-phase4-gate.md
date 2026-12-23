# Gate 45: navigation and search restoration

**Decision: PASS for macOS** (2026-12-23). Windows and Linux/Flatpak app runs were not covered. A real Jellyfin server was covered afterwards; see [Real server](#real-server-after-the-gate).

## Revision and host

- HEAD `ffca878f6408d4a72242530cd47993a31fc7ea54` with uncommitted Phase 2, 3 and 4 work, including untracked `src/app/search_focus.rs`, `src/player/report.rs` and `src/player/scrub.rs`.
- macOS arm64, `PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig"`.

## Commands, on the final tree

| Command | Result |
| --- | --- |
| `cargo fmt --all -- --check` | pass (first run failed on two spots in `src/search.rs`; fixed) |
| `cargo clippy --release --locked --all-targets -- -D warnings` | pass |
| `cargo test --release --locked` | 117 passed, 0 failed (113 before this gate) |
| `cargo build --release --locked` | pass; `Compiling tbis` confirmed after each source edit |
| `git diff --check` | pass |

Warnings: unused dependency `zip`; `block 0.1.6` future incompatibility. Both are outside Phase 4.

## Found and fixed at this gate

| Problem (observed natively) | Fix | Retest |
| --- | --- | --- |
| When the focused control stopped being drawn (Tab out of the recent list; account menu then Escape), `cmd-F` and other shortcuts went dead | `on_focus_lost` refocuses the app on the main screen with no Player (`src/app.rs`) | observed fixed |
| Shift-Tab from Clear left the closed recent list on screen until something else repainted | focus-out handler deferred out of the draw (`src/app/search_focus.rs`) | observed fixed |
| Clearing the query while a Series Play lookup was pending still opened the Player | a query change cancels the lookup (`src/app/search_focus.rs`) | observed fixed for × and typing; Escape in the field uses the same change event (read from gpui-kit source) |

These three fixes have **no automated regression**: the repository has no GPUI window test harness.

## Automated (unit tests, no window)

Added in `src/search.rs`: a server item replaces its local match at the same index; duplicate server IDs make one card with the later metadata; a failed category keeps its matches and a later answer clears the failure; an empty category is shown only while it has an error.

## Observed (native macOS, scripted fake server, synthetic keyboard and pointer input)

- Sign in; Home, Movies, Series; Backdrops on (tab pages only) and off; Movie, Series and Episode pages; Settings; Watch stats.
- Title bar: no tab selected on Search, Settings or Watch stats; Movie and Series pages keep their tab; dismissing restores the selection.
- Back from a result by button, `cmd-[` and mouse Back: same query, results and scroll. Episode → Series → results also restored. Search over a detail page, then a result: Back reaches result, search, detail, tab.
- Back at a tab root does nothing and leaves a pending Play running. `cmd-[` in the field does not navigate.
- Stale lookup: Back and query change while the Next Up lookup was delayed opened no Player.
- Direct Play and close returns to the same scroll. A second direct Play from the same card resumed at the new position.
- Scroll: a changed query starts at the top. After narrowing to 800 × 560 with a result open, Back stays in bounds but the opened row is out of view (documented in 39).
- `cmd-F` on a result's page lifts Search with the old results. Back dismisses it to the page; the next Back goes to the tab, not the results.
- Recent searches: single Clear stays cleared after relaunch; click, Enter, Space and held Enter each ran one search; press and drag off ran nothing; blank page, title-bar tab, account menu, `cmd-2`, `cmd-[` close the list; app switch keeps it.
- Pending: "Searching…" beside local matches until the last answer; "Searching…" alone without local matches; gone on short query and clear.
- Each category delayed and failed alone, all three failed, and one failed with the rest empty. Failures showed their own error and Retry, never "No matches". A late Movies section pushed Series down.
- Retry: one request for that category, a second press while pending ignored, works while another category is pending, by mouse, Enter and Space. A repeat failure kept focus on Retry. A query change during a delayed Retry dropped the old answer.
- A watched check appeared on a locally matched card in place; the library-only card stayed.
- Long query and long title.

## Read from source only

- Library and search requests use the same fields and image parameters, so replacing a local item loses nothing.

## Not verified

- Windows and Linux/Flatpak app runs.
- VoiceOver; physical mouse Back button and trackpad; flicker as judged by eye (only still frames were taken).
- At 800 × 560: the recent list, error banners and "Searching…". Other bundled themes (the new recent-row focus fill).

## Decisions per ticket

| Ticket | Decision | Open risk | Owner |
| --- | --- | --- | --- |
| 35 | PASS | none found | — |
| 36 | PASS | none found | — |
| 37 | PASS (with cancellation fix) | no automated regression for the fix | Phase 6, ticket 73 |
| 38 | PASS | Back after `cmd-F` on a result's page skips the results | product owner |
| 39 | PASS | resize can move the opened row out of view | accepted limit |
| 40 | PASS (with two focus fixes) | no automated regressions; Tab past the last row closes the list | 67 / 73 |
| 41 | PASS | none found | — |
| 42 | PASS | late section shifts later ones | product owner |
| 43 | PASS | pending Retry only dims (no spinner, despite the handoff): `error_banner` has no icon to spin; shared with Home and Library | product owner |
| 44 | PASS | watched check on a poster is stale after Play until the query changes; duplicate IDs checked by unit test only | product owner |

## Recommendations awaiting the owner

1. **38, `cmd-F` on a result's page: change it.** Dismissing the lifted Search should return to the page and keep Search suspended beneath, so the next Back reaches the results. Today the result set is silently lost. Small change to `search_depth` handling.
2. **42, late categories: keep.** A fixed order with independent answers is worth the shift; holding sections back would undo ticket 42.
3. **44, no reload after Play: keep.** Only the watched check on Movie and Series posters goes stale. Episode rows show neither progress nor watched state, and playback fetches a fresh start position.

## Real server, after the gate

macOS arm64 against a Jellyfin 12.2.0 server with a non-admin account, using a throwaway data directory and a loopback proxy that logged requests without tokens. The account's watch state was restored.

Observed on the gate tree, no regression found: sign-in; search and recent searches; Back from an Episode and from Series → season → Episode kept query, results, scroll and season; Direct Play, seek and pause with matching progress reports; scrub preview with no token in the URL; a bitrate change to a transcode sent `Stopped` before the new session and kept position and pause; close sent one `Stopped` and one encoder `DELETE`.

Three playback problems were found there and fixed:

| Problem | Fix |
| --- | --- |
| A capped stream had the server's default subtitle drawn in and no subtitle control | the pick, else the language preference, else the server default is drawn in; the menu offers Off and every track (`src/player/subtitles.rs`) |
| The file's format badges stayed on a converted stream | hidden unless the file itself plays (`src/jellyfin/types.rs`) |
| A slow `Stopped` held back the encoder `DELETE`, which a quit could then lose | both are sent together (`src/jellyfin/api.rs`) |

After the fixes: `cargo test --release --locked` 121 passed; clippy with `-D warnings` and the format check pass. On a 4 Mbps stream of an HDR file with image subtitles: badges hidden, a picked track was drawn in and stayed selected back on Original, Off sent no subtitle, and `cmd-Q` sent `Stopped` and the `DELETE` before the app exited.

Not covered on the real server: Quick Connect, picture-in-picture, Up Next and skip buttons, finishing a video, search failures and Retry, text subtitle burn-in, sidecar subtitles on a transcode, subtitle shortcuts, a quit while `Stopped` is slow.

Known limit: for languages Settings does not offer, the server and mpv can report different codes (`ces`, `cs`), so a language pick may not carry between titles across Original and a capped stream.

## Also noted

- The first test launch exited before any input, with no crash report or output; not seen again. The three `tbis` crash reports dated today predate this session.
- One run put a `/` in the search field that the script did not type and ignored two × clicks. The same sequence passed on repeat; likely outside input.
- The installed `/Applications/tbis.app` and its data were not touched.
