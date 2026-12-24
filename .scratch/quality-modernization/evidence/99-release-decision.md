# Release decision (ticket 99): HOLD

**Overtaken: the owner released 0.13.0 on 2026-12-24 with the gates still on hold.** The record below is as written before that; see [Released anyway](#released-anyway).

**Do not merge to `prod`.** Static checks pass on macOS and in Linux CI, but Phases 6–8 have not been seen running.

## Integrated suite

macOS 27.2.1, `quality-phase-9`:

- `cargo fmt --all -- --check`
- `cargo clippy --release --all-targets --locked -- -D warnings`
- `cargo test --release --locked`: 138 passed
- `cargo build --release --locked`

Linux CI passes on PRs #3–#7. It first failed on #5–#7 on a Clippy lint in Phase 6 code that the local toolchain (1.100) does not raise and CI's (1.99.1) does; fixed on `quality-phase-6` and merged forward.

## By platform

| Area | macOS | Windows | Linux |
| --- | --- | --- | --- |
| Compile | Pass locally | **Not built** since the Phase 2 branch | Pass in CI, Phases 2–8 |
| Tests | 138 pass | Not run | Pass in CI, Phases 2–8 |
| Packaging | Not run | Not run | Flatpak candidate not run |
| Login, switching, navigation, playback | Last seen at Phases 4–5 | Not run | Not run |
| Keyboard and pointer (Phase 6) | **Not seen** | Not run | Not run |
| Native surfaces (PiP, media keys) | **Not seen** since the Phase 6 changes | Not run | Not run |
| Settings and updates (Phase 8) | Fixtures only | Fixtures only (release selection) | No self-update |

## Comparison with the baseline

No performance or visual comparison exists: ticket 07's timings and ticket 83's measurements were never taken.

## Change review

- No new dependencies (`Cargo.toml` is unchanged from `main`).
- `src/home.rs` is now 1,094 lines, 1,049 before its tests (625 on `main`): split its hero or row loading next. `app.rs` (1,004) and `config.rs` (1,037) pass 1,000 only with tests.
- One-way change: a released updater fetches the next release, so faults in Phase 8's selection or bundle swap need a manual download to fix.

## By phase

| Phase (gate) | Decision | Open risk | Owner |
| --- | --- | --- | --- |
| 1 (07) | Deferred | No runtime baseline | Owner |
| 2 (20) | Pass | macOS system-quit draft loss, accepted | Owner |
| 3 (34) | Pass with exceptions | Launch abort on unloadable config; held sleep assertion; no Windows or Linux app run | Owner |
| 4 (45), 5 (59) | Pass, macOS | No Windows or Linux app run; Next Up never seen | Owner |
| 6 (73), 7 (83), 8 (94) | **Hold** | No live run, no measurements | Owner |
| 9 (95–98) | Done | Hero contrast and cross-page toggle order are unverified risks | Owner |

## Blockers, in order

1. One macOS live run of the Phase 6–8 behavior (scenes in ticket 95).
2. A Windows build (`windows.yml`) before a Windows zip ships.
3. A real update from the previous release on a disposable copy, on macOS and Windows.

**Deferred decisions:** signing key (92); uncapped Library and history responses (90); paging (82); release toolchain pin (98); Hero scrim (96).

## Released anyway

v0.13.0, from `prod`, for macOS, Windows and Linux.

Done since the record above:

- The stack merged with `prod`'s gpui-kit 0.12 and a macOS live run of much of the Phase 6 behavior (see [100](100-open-item-fixes.md)).
- Windows CI built, tested and self-tested the merged tree.
- Updates are signed; both published signatures verify against the app's embedded key.

Still not done at release:

- No Windows or Linux app run.
- No update from an installed release, so no relaunch.
- Phases 6–8 gates: still hold. The unseen scenes are listed in 100.

Found after release: 0.12.0 and 0.13.0 declare macOS 13 but their bundled libraries need 15. `main` and the Homebrew cask now say 15.
