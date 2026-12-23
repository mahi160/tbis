# Phase 2 gate (ticket 20), 2026-12-23

**Decision: HOLD.** Nothing has run on native Windows, and no installed update has been relaunched. 08, 11, 15 and 17 are blocked on that. 09, 10, 12, 13, 14, 16, 18 and 19 pass.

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

## Not verified

- **All native Windows behavior:** 08 scenarios 2–5, 11 second launch / `--self-test` / update relaunch, 15 label, 17 save while another program holds the file.
- Installed-update relaunch on macOS (needs a real install). The updater's failed-draft path (18 scenario 4) is source inspection only; its notice is a transient notification.
- Linux and Windows GUI. No real Jellyfin server (device label on its dashboard).
- UI: redirect during Quick Connect polling/login (unit-tested); expired code and Quick Connect disabled (unchanged); previews across autoplay or a bitrate change (inspection: `ScrubTiles` is per `Playback`).

## Per-ticket decisions and open risks

| Ticket | Decision | Open risk | Owner |
| --- | --- | --- | --- |
| 08 | **HOLD** | No native swap/cleanup evidence; `installed()` may reject the renamed exe at relaunch (predates this change). Legacy `.old` files are kept by design | Windows tester |
| 09 | PASS | Searches left by a logout made before this change remain until the next logout | Product owner |
| 10 | PASS | Legacy shared memory claimed by the saved session may include another account's picks; server identity is the URL string; older builds drop the new map. Quality and subtitle delay: unit tests only | Product owner |
| 11 | **HOLD** | Windows and installed-update relaunch; refused launch is silent; builds older than this take no lock | Windows tester; release owner; product owner |
| 12 | PASS | An `http` address upgraded to `https` receives the password once at the entered address | Product owner |
| 13 | PASS | Listed UI paths above | Verifier |
| 14 | PASS | Autoplay/bitrate isolation by inspection; tile response size unbounded | Verifier |
| 15 | **HOLD** | Windows label never executed; no real-server check | Windows tester |
| 16 | PASS after fix | No regression test; a file that becomes unreadable while a draft is pending is not re-checked, and Retry overwrites external edits | Ticket 16 owner; product owner |
| 17 | **HOLD** | Windows replacement behavior; xattrs, ACLs and hard links are not carried over | Windows tester |
| 18 | PASS (macOS) | **AppKit `terminate` bypasses the warning and loses a draft that cannot be saved** (observed via `NSRunningApplication.terminate`; Dock Quit, logout and shutdown use it, not clicked). Handoff allows best-effort flush only; owner should confirm that is acceptable | Product owner |
| 19 | PASS | None found. Unrelated note: the Movies sort label once lagged a selection until the next redraw (`library.rs` unchanged) | Ticket 55 owner |
| 20 | **HOLD** | Native Windows and installed-update evidence, or a documented owner exception | Product/repository owner |

## Closing the hold

`.github/workflows/windows.yml` runs tests, clippy and the bundle self-test on `windows-2025`, but needs the tree on a remote branch; commit and push were not authorized. It does not cover the interactive scenarios (real update swap, second launch, locked files, device label), which need a Windows host.
