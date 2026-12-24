# Phase 2 gate (ticket 20), 2026-12-23

**Decision: PASS (2026-12-23).** 08–19 and 20 pass. The first decision the same day was HOLD for missing native Windows and installed-update evidence; [the resolution](#hold-resolution-2026-12-23) supplies it. Sections up to it describe the first pass.

## Revision and hosts

- HEAD `ffca878f6408d4a72242530cd47993a31fc7ea54` plus the uncommitted tree: `git diff HEAD` SHA-256 `0de41dea89f45538…`, untracked `src/player/scrub.rs` `3cdd1ceeb44d1f56…`. Diff: 22 files, +1017/-169. It includes the Phase 2 work, the gate's fixes and its tests.
- macOS 27.2.1 (26B131), arm64, rustc/cargo 1.100.1, with `PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig"`.
- Linux: Docker `ubuntu:24.04` (24.04.5, aarch64), rustc 1.99.1, as a non-root user.
- Windows: cross-clippy in that image (cargo-xwin 0.25.0). Type and lint coverage only; nothing executed.

## Failures found and fixed during the gate

| Owner | Failure | Fix |
| --- | --- | --- |
| 18 | First `cargo test --release --locked` did not compile: `cx.on_action` in `src/app.rs` resolved to `Context::on_action` (E0061) | `App::on_action(cx, …)` |
| 18, 19 | First `cargo fmt --all -- --check` failed in `src/app.rs` | Two reflows |
| 16, 18 | An editor gpui kept alive after Settings closed was reused. It showed stale text over an externally changed file, and typing **overwrote an unreadable (invalid UTF-8) `mpv.conf`** | `src/settings.rs`: only an unsaved draft outranks the file; otherwise re-read, and drop the editor if the read fails |
| 20 | Gate's own tests: two compile errors; two permission tests fail as root (101 passed, 2 failed in Docker) | Fixed the tests; ran Linux as non-root |

The third fix was reproduced in the GUI before the change and rechecked after it (bytes unchanged; external edit shown). It has **no automated regression**: `MpvConfigDraft` reads the real app-support path, so a test needs that path to be injectable. Owner: Ticket 16.

## Commands, final tree

| Host | Command | Result |
| --- | --- | --- |
| macOS | `cargo fmt --all -- --check`; `git diff --check` | pass |
| macOS | `cargo clippy --release --all-targets --locked -- -D warnings` | pass |
| macOS | `cargo test --release --locked` | 107 passed, 0 failed (tbis recompiled) |
| macOS | `cargo build --release --locked` | pass (tbis recompiled); GUI evidence uses this binary after the `settings.rs` fix |
| Linux | `cargo build`, `test`, `clippy` (same flags) | pass; 103 passed, 0 failed |
| Windows cross | `cargo xwin clippy --target x86_64-pc-windows-msvc --all-targets --locked -- -D warnings` | pass (`MPV_LIB_DIR` pointed at an empty folder) |

Warnings: future-incompatibility notice for `block v0.1.6` (macOS); two cc-rs "compiler family detection failed" (Windows cross). Local `cargo xwin` on macOS could not run (`llvm-lib` missing).

Tests added by the gate: logout/search and per-account memory and migration (`config.rs`), instance lock (`support_dir.rs`), redirects with a following control (`jellyfin/auth.rs`), header-only trickplay URL (`jellyfin/images.rs`), device label and ID (`jellyfin/mod.rs`), safe `mpv.conf` replacement (`mpv/mod.rs`), backup ownership (`update/bundle.rs`).

## macOS GUI evidence

Release dev build (`tbis-dev`) under a disposable `HOME`, local fake Jellyfin server, fake credentials, generated media. Mostly 800×560; the unreadable-file note also at 1280×800; banner and quit dialog in all four themes. Screenshots and logs are in `/tmp/tbis20/` (temporary). The installed app and its data were not touched.

- **Redirects:** 307 on password sign-in and Quick Connect start not followed; message readable. Wrong password distinct. Quick Connect pending, approved and cancel work.
- **Accounts:** logout and HTTP 401 during playback clear session and searches, keep per-account memory. A second user got none of the first's audio choice; the first got audio and speed back. Quit and window close saved choices.
- **Instance:** second launch refused, config unchanged; launch works after `kill -9`.
- **Previews:** no token in URLs; one fetch per sheet; memory levelled off; 404 leaves the time label and seeking working; closing and logging out during a fetch did not crash.
- **mpv.conf:** missing, valid, invalid UTF-8, unreadable, directory, read-only; blocked write keeps the bytes and draft, Retry writes the latest; failed then retried blank-to-reset; draft survives Back and tabs; cmd-Q, cmd-W and close button save mid-debounce or warn; Escape, Return, repeats and backdrop clicks keep the app open; Quit Without Saving leaves the file; cmd-W in PiP returns to the Player; no banner over video.
- **Preference failures:** warning once across consecutive failures from Settings, both sorts, searches and Player close; quiet on recovery and re-armed; logout keeps its own warning. Logs held no token, user ID or search text.

One late run happened while the desktop was in use (one input abort, one unexplained playback start). Its sort results were confirmed from the log and config.

## Hold resolution, 2026-12-23

Owner authorized committing the tree to `verify/phase-2`, pushing it and dispatching `windows.yml`; separately chose a macOS update test on a throwaway copy and accepted the system-quit draft loss. No merge, tag or release. The repository is public; a secret and private-address scan of the committed files found only test fixtures. `gh` calls used the `mahi160` token; the active account was not changed. The working tree and its branch were left as they were.

- `c5ac085`: the gate tree on HEAD `ffca878`, unmodified `windows.yml`.
- `087ec40`: adds the Windows held-file test (also in the working tree) and, on that branch only, `scripts/verify-phase2-{windows.ps1,fixture.py}` plus a workflow step. Product code is identical, and matches the working tree.

| Run | Result |
| --- | --- |
| [Windows 51246235616](https://github.com/mahi160/tbis/actions/runs/51246235616), `c5ac085` | pass: 100 tests, strict Clippy, bundle, import gate, `--self-test` |
| [Windows 51246861961](https://github.com/mahi160/tbis/actions/runs/51246861961), `087ec40` | pass: 101 tests, the same, and 40/40 native scenario checks |
| Linux x86-64 [51246236650](https://github.com/mahi160/tbis/actions/runs/51246236650), [51246861270](https://github.com/mahi160/tbis/actions/runs/51246861270) | pass: formatting, build, 103 tests, strict Clippy |

Windows host: GitHub `windows-2025` runner, rustc 1.100.1. The packaged `tbis.exe` ran as a portable copy with its data in the runner's `%APPDATA%\tbis`, against a local fake Jellyfin and a local `api.github.com` (hosts entry and throwaway CA). Artifact `phase2-evidence` holds results, request log, `tbis.log` and screenshots; it expires, and `04-after-update.png` still shows the old window.

- **08.2–08.5:** unrelated `.old` files, staging-like folders and an unmarked interrupted update survive a first launch and a later update. The update, started from the app's dialog, renamed `tbis.exe`, `libmpv-2.dll` and the rest to the long names, relaunched the new exe and removed its own leftovers. A locked backup kept the marked folder; the next launch finished.
- **11:** second launch exited 0 after 5 s with the first instance and config untouched; `--self-test` passed beside the open app; quit-and-reopen and kill-and-reopen start; the update relaunched signed in. No token, password or secret in `tbis.log`.
- **15:** password sign-in, Quick Connect start and signed-in requests all sent `Device="Windows"` with one device ID, unchanged across the update.
- **17:** `user_config_held_by_another_program_is_saved_or_kept` passes for share modes none, read, read+write and all: the save succeeds or the original stays whole. A function-level test, not driven through Settings.

**macOS update relaunch (11.4):** a throwaway `tbis.app` in `/tmp` with its own bundle ID. The build was patched only to use a fixed temporary data folder and to send `api.github.com` to a local server. From the app's dialog it downloaded, verified the signature, swapped the bundle and relaunched: old PID gone, new one running from the same path, no staging left, still signed in with the same device ID. The installed app was not touched.

## Not verified

- A real Jellyfin server (device label on its dashboard). A live Linux session (label covered by the unit test on Linux).
- Windows and Linux playback, and the Windows mpv.conf editor UI.
- A release-signed update from real GitHub.
- UI: redirect during Quick Connect polling/login (unit-tested); expired code and Quick Connect disabled (unchanged); previews across autoplay or a bitrate change (inspection: `ScrubTiles` is per `Playback`). The updater's failed-draft notice is source inspection only.

## Per-ticket decisions and open risks

| Ticket | Decision | Open risk | Owner |
| --- | --- | --- | --- |
| 08 | PASS | Legacy `.old` files are kept by design; interrupted updates need manual recovery | Product owner |
| 09 | PASS | Searches left by a logout made before this change remain until the next logout | Product owner |
| 10 | PASS | Legacy shared memory claimed by the saved session may include another account's picks; server identity is the URL string; older builds drop the new map. Quality and subtitle delay: unit tests only | Product owner |
| 11 | PASS | Refused launch is silent; builds older than this take no lock | Product owner |
| 12 | PASS | An `http` address upgraded to `https` receives the password once at the entered address | Product owner |
| 13 | PASS | UI paths listed above | Verifier |
| 14 | PASS | Autoplay/bitrate isolation by inspection; tile response size unbounded | Verifier |
| 15 | PASS | No real-server check | Product owner |
| 16 | PASS after fix | No regression test; a file that becomes unreadable while a draft is pending is not re-checked, and Retry overwrites external edits | Ticket 16 owner; product owner |
| 17 | PASS | Xattrs, ACLs and hard links are not carried over | Product owner |
| 18 | PASS | AppKit `terminate` loses a draft that cannot be saved. **Accepted by the owner, 2026-12-23** | Product owner |
| 19 | PASS | None found. Unrelated: the Movies sort label once lagged a selection until the next redraw (`library.rs` unchanged) | Ticket 55 owner |
| 20 | PASS | The items under Not verified | Verifier |
