# Ticket 07 — Linux lint holds resolved

**2026-12-16. Tickets 02/03: PASS. Gate 07: HOLD for remaining runtime baseline only.** Earlier passing evidence is retained; earlier native lint failures remain historical red evidence, not the current result.

## Authorization, revision and scope

Owner explicitly authorized the proposed three Linux lint fixes, commit and push to existing PR #2. Started on `ticket-07-ci-evidence`, HEAD `33ba94dbd041e801bc148b389290825d4d148f51`, preserving five uncommitted documentation edits and untracked scratch backlog. Published commit **`ffca878f6408d4a72242530cd47993a31fc7ea54`**, changing exactly four Rust files:

- `src/now_playing.rs`: Linux remote commands are an empty enum because no Linux media-key backend exists. macOS/Windows keep their existing command variants.
- `src/player/controls.rs`: Linux exhaustively matches the uninhabited command; existing non-Linux handler unchanged.
- `src/platform/linux/power.rs`: named `_release` ownership field retains the sender until guard drop; no removal, early release or new suppression. Added one no-bus unit test verifying the actual guard keeps the channel connected while alive and disconnects it when dropped.
- `src/platform/linux/video/mod.rs`: box only the large Wayland surface variant. Existing attach, move and destruction ownership retained; no renderer/frame-loop changes. One allocation at attachment, no performance claim.

No manifest, lockfile, workflow, UI, account or dependency-version changes in this commit. No new allow/expect lint suppression. No merge, tag, dispatch, installation, release or further ticket work. Isolated guest process/profile from earlier evidence was not read, restarted or remeasured in this lint-only follow-up.

## Red evidence and diagnosis

Reused actual native failure [PR run 49833936195](https://github.com/mahi160/tbis/actions/runs/49833936195) at 33ba94d, strict command exit **101** for two dead-code errors and `clippy::large_enum_variant`. No redundant pre-fix full batch or cross-compilation masquerading as native Linux. Compiler diagnostics identify the minimal code sites; no speculative runtime instrumentation was needed.

Inspected Linux no-op Now Playing backend, command consumer/channel wiring, power worker receive/drop semantics, Wayland surface destructor and move methods, platform power counterparts and ADR-0001. Predictions matched the diagnostics: a missing command producer requires no Linux command inhabitants; sender ownership is intentional rather than a removable unused resource; boxed Wayland ownership reduces the enum payload without changing cleanup. Native green execution below verifies the fixes rather than weakening the command.

## Affected local checks — native macOS

Used existing documented libarchive environment:

```sh
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cargo fmt --all -- --check
cargo clippy --release --all-targets --locked -- -D warnings
cargo test --release --locked now_playing::tests
```

- First fmt check failed for the new multi-line tuple layout only; later checks in that `&&` batch did not run. Applied the exact formatting diff using a targeted edit, not repository-wide formatting.
- Corrected fmt check: **PASS**.
- Strict release Clippy: **PASS**, **36.61 s**, actual app compilation/check observed. This validates the shared/non-Linux changes, not Linux execution.
- Focused Now Playing tests: **2 passed / 0 failed / 93 filtered**, compilation **7.18 s**, execution **0.00 s**. Historical full macOS **95/95** evidence reused; no new full-suite claim.
- Current Cargo `block 0.1.6` future-incompatibility notice emitted in Clippy/tests. Stored detailed diagnostic remains the prior report, upstream **SSheldon/rust-block**, “static of uninhabited type.” No fresh detailed report or zip-warning reproduction claimed in this check batch. Dependency warning tracking remains maintainer/ticket 98.

## Authorized Rust-only commit and publication

Reviewed the complete four-file source diff; `git diff --check` and dependency diff checks passed. Actual commands:

```sh
git add -- src/now_playing.rs src/player/controls.rs src/platform/linux/power.rs src/platform/linux/video/mod.rs
git diff --cached --stat
git commit -m "fix(linux): model absent remote commands and retain surface guards"
git push origin ticket-07-ci-evidence
```

All succeeded. [PR #2](https://github.com/mahi160/tbis/pull/2) remains open, not merged. Its total diff includes earlier workflow edits, but **this update from 33ba94d to ffca878 is Rust-only** (`git diff HEAD^ HEAD --name-only` lists only the four `.rs` paths above). This is a real functional fix, not a synthetic source change to trigger CI.

## Actual native PR execution — PASS

[Run **49839963613**](https://github.com/mahi160/tbis/actions/runs/49839963613), event **pull_request**, head SHA **ffca878f6408d4a72242530cd47993a31fc7ea54**, conclusion **success**:

| Job / command | Actual outcome |
| --- | --- |
| [Formatting 153570640651](https://github.com/mahi160/tbis/actions/runs/49839963613/job/153570640651) | **PASS**, one independent job, **16 s**, `cargo fmt --all -- --check` |
| [Native build/test 153570641280](https://github.com/mahi160/tbis/actions/runs/49839963613/job/153570641280) | **PASS**, all steps successful |
| Existing native setup script | **PASS** |
| `rustup toolchain install 1.99.1 --profile minimal --component clippy` | **PASS** |
| `cargo build --release --locked` | **PASS**, **8m 20s** |
| `cargo test --release --locked` | **PASS**, **91 passed / 0 failed / 0 ignored / 0 measured / 0 filtered**, compilation **10.63 s**, execution **30.04 s** |
| `cargo clippy --release --all-targets --locked -- -D warnings` | **PASS**, **1m 25s** |

Native hosted OS: **Ubuntu 24.04.5**, image **ubuntu-24.04 / 20261129.29.1**. Toolchain: **Rust 1.99.1 (58cf8f9c3 2026-10-13)**, rustc host **x86_64-unknown-linux-gnu**, LLVM **23.1.1**. Native log explicitly includes passing `platform::linux::power::tests::guard_keeps_release_channel_alive_until_drop`. Linux count increased from **90 to 91** because of this single new Linux-only test; macOS count is a separate OS-specific set, not a combined total.

Exactly one Formatting job ran before the separate native build finished. This closes the actual Rust-only PR-update requirement under the already confirmed **per-workflow-run** policy. Automatic push run [49839944167](https://github.com/mahi160/tbis/actions/runs/49839944167) also concluded **success**, both jobs successful; its logs were not used as duplicate proof of command timings.

Prior strict failure and current strict success together establish native warning enforcement without suppression and a clean current app lint result. Filtered current build/test/Clippy log excerpts showed no app warnings/errors. This is not a native Wayland/X11 playback session; no desktop video or Windows execution claimed.

Actual read-only evidence retrieval:

```sh
gh run list --repo mahi160/tbis --branch ticket-07-ci-evidence --limit 4 --json databaseId,event,headSha,status,conclusion,url
gh run view 49839963613 --repo mahi160/tbis --json status,conclusion,headSha,event,jobs
gh run view 49839963613 --repo mahi160/tbis --job 153570641280 --log
gh run view 49839944167 --repo mahi160/tbis --json status,conclusion,jobs
```

Metadata and final log retrieval succeeded. One initial bounded poll batch timed out after **270 seconds** while CI was still building; later bounded status checks retrieved final success. Timeout was not treated as a CI failure or pass. No workflow dispatch/rerun or separate runner provisioning requested.

## Final decisions and remaining owner

- **01–06: PASS / done.** 02's actual Rust-only scheduling hold and 03's current strict-native-lint hold are closed. Retain earlier macOS, documentation and local atomic-publication passes.
- **07: HOLD / blocked.** Only the remaining comparable runtime baseline is outstanding: repeated cold/warm actionable Home timings (n=0), Library/fixture/workload/art/network conditions, exact theme/display scale and available GPU/footprint coverage. Earlier matching-build input-idle CPU/RSS observations remain valid only with their recorded conditions and revision; no new measurements or speedup claim here.
- Owner: product/repository owner plus native macOS tester. Reconfirm isolated guest session/executable provenance before further baseline work. Metrics-only scope; no saved credential reads, private locator publication or normal-account replacement.

Five original documentation edits and private scratch files remain uncommitted; no data/profile cleanup or process termination attempted. Final dependency, whitespace, status and local link checks recorded in the caller's verification. Do not start Phase 2; follow ticket 07's baseline-only blocker prompt and stop.
