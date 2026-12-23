# Phase 1 verification evidence — ticket 07

Follow-up: [2026-12-16 hold resolution evidence](07-hold-followup.md) resolves formatting policy to per-run and retrieves historical native Linux build/test evidence; remaining holds persist. The original record below is preserved as execution history.

## Scope and provenance

Verified 2026-12-15 UTC. Starting HEAD: `cfbaab612c9669c4bf491722731713473ac67139` (audit baseline unchanged). Tickets 01–06 all read **implemented, awaiting gate** before execution; ticket 07 was **ready-for-agent**. Read AGENTS.md, PLAN Working agreement/Next-ticket prompt/Phase protocol, all seven tickets, README and relevant workflows/ADRs. No glossary found in the bounded repository search (`find . -maxdepth 4 -iname '*glossary*'`).

Pre-existing tracked edits: `.github/workflows/linux.yml`, `.github/workflows/release.yml`, `README.md`, `docs/adr/0001-mpv-native-layer-under-gpui.md`, `docs/adr/0005-embed-tailscale-rs-for-tailnet-access.md`, `docs/adr/0008-edr-output-on-the-metal-layer.md`, `docs/windows.md`; untracked `.scratch/quality-modernization/`. Combined product diff reviewed: 7 files, 38 insertions, 6 deletions. Existing changes preserved. No app source or dependency changes. No real commit, push, tag, installation, workflow dispatch, bundle or release performed. Disposable local-only Git objects/refs were created for the explicitly requested tests.

## Host and environment

- `sw_vers`: macOS **27.2.1**, build **26B131** (authoritative host probe; tester abbreviated this to 27.2).
- `uname -m`: arm64; `sysctl -n machdep.cpu.brand_string hw.memsize`: Apple M4, 17,179,869,184 bytes (16 GiB).
- `rustc -Vv`: 1.100.1 (20ddd0171 2026-11-25), aarch64-apple-darwin, LLVM 23.1.5; `cargo -V`: 1.100.1 (3acc79c0c 2026-11-05).
- `rustup component list --installed`: native Clippy and rustfmt available (also a Windows Rust std target; this is NOT native Windows evidence).
- `brew list --versions mpv pkgconf libarchive`: mpv 0.42.0_1, pkgconf 3.0.11, libarchive 3.8.11. Prerequisites were already installed; no `brew install` or linking performed.

Native batch used fresh `/bin/bash --noprofile --norc` shells, first executing the README expression:

```sh
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
```

Unset-path and populated-path probes both succeeded, including a confirming parent-session probe:

```sh
unset PKG_CONFIG_PATH
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
pkg-config --modversion libarchive mpv
PKG_CONFIG_PATH=/tmp/tbis-existing-pkgconfig
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
test "$PKG_CONFIG_PATH" = "$(brew --prefix libarchive)/lib/pkgconfig:/tmp/tbis-existing-pkgconfig"
pkg-config --modversion libarchive mpv
```

Both discoveries returned **3.8.11 / 2.6.0** (the latter is mpv's pkg-config API version, not the Homebrew package version). Effective first path was `/opt/homebrew/opt/libarchive/lib/pkgconfig`, derived dynamically, not hardcoded in instructions. Populated case retained the sentinel after a colon. No global shell customization or linking was required. Package provisioning on an empty machine was not exercised.

## One integrated native batch

Tester executed once each; parent inspected logs, reusing results rather than rerunning Cargo. Local raw logs: `/tmp/tbis-verify.UYVwKq/` (temporary, not a durable artifact).

| Actual command | Exit | Wall time | Evidence |
| --- | --- | --- | --- |
| `cargo fmt --all -- --check` | 0 | 1 s | No formatting diff |
| `cargo clippy --release --all-targets --locked -- -D warnings` | 0 | 2 s | Cached release check, Cargo reports 1.41 s; not a fresh full dependency lint |
| `cargo test --release --locked` | 0 | 31 s | **95 passed, 0 failed, 0 ignored, 0 measured, 0 filtered**; execution 30.03 s |
| `cargo build --release --locked` | 0 | 29 s | Explicit `Compiling tbis v0.6.0`; Cargo reports 28.86 s |

Count equals the prior audit's 95 passing tests; no numerical improvement or new app coverage is claimed. No app Rust changed in this phase. Build times above describe this cached local workspace, not clean-build benchmarks. No screenshots were taken.

Dependency/manifest warnings, distinct from project Clippy failures:

1. **Current Cargo notice reproduced** in Clippy, test and build: `block v0.1.6` contains code rejected by a future Rust version. `cargo report future-incompatibilities --id 1` (exit 0) identifies **http://github.com/SSheldon/rust-block**, `src/lib.rs:64`, `static _NSConcreteStackBlock: Class;`, diagnostic **“static of uninhabited type”**, Rust issue 74840. The detailed diagnostic comes from Cargo's stored report; current batch emission establishes that Cargo still reports it, not that the dependency was freshly recompiled. Owner: upstream **SSheldon/rust-block**; repository maintainer tracks downstream action in ticket 98. No dependency version or patch changed.
2. Fresh app build emitted Cargo manifest warning **unused dependency `zip`**, Cargo.toml:22 (`cargo::unused_dependencies` warn). This did not fail build or the strict Clippy command and is not a failed rustc Clippy lint. Owner: repository maintainer/ticket 98. No dependency removal authorized here.

## Focused regression evidence

### 02: Formatting

Tester used a disposable Cargo project under `/private/tmp/fmt-reg.QfQK`, source `fn main(){println!("x");}`. Actual `cargo fmt --all -- --check` failed nonzero and emitted the expected diff; source remained byte-for-byte unchanged. Repository formatted-code check passed. This verifies reporting/non-rewriting behavior, not GitHub scheduling.

Inspection of all `.github` formatting references (`rg -n 'cargo fmt' .github`) found exactly one command, in Linux's independent `fmt` job. It has checkout + stable/rustfmt only, no native prerequisites, build or `needs`. `pull_request` is unfiltered, so Rust-only edits match. **No actual PR event/run evidence was available.** Both unfiltered `push` and `pull_request` remain: a same-repository PR update can match two workflow runs, each with one formatting job. Do not claim once-per-change across events. Owner: CI maintainer to supply run evidence and resolve whether the intended invariant is per-run or per-change; avoid silently changing trigger policy in gate 07.

### 03/04: Strict lint and publication chain

Tester ran the strict command on a disposable dependency-free project with `fn main(){let unused=1;}` using `cargo clippy --release --all-targets --locked --offline -- -D warnings` (generated fixture lockfile). It failed nonzero for bin and bin test, with `-D unused-variables` implied by `-D warnings`. This verifies native local warning-as-error behavior; it is not Linux or actual CI execution.

Workflow inspection: Linux installs Clippy on pinned 1.99.1 and retains original locked release build/test commands and native setup. No lint suppression. Native **Ubuntu 24.04 x86-64 / Rust 1.99.1 install and strict lint/build/test remain unrun**. Local `docker info --format '{{.OSType}}/{{.Architecture}}'` returned `linux/aarch64`; that is neither the required native x86-64 runner evidence nor a test run. No image install/pull attempted.

macOS workflow requests Clippy, reuses existing libarchive environment, tests then lints then bundles. One `sh scripts/bundle.sh` invocation remains. Default success-only steps have no `continue-on-error` or bypass; `publish.needs` is `[prepare, macos, windows]`. A failed macOS job therefore blocks bundling/publication by inspected Actions semantics. `git diff --exit-code cfbaab6 -- .github/workflows/windows.yml` returned 0: Windows lint/test coverage unchanged. This is a local native macOS pass + workflow inspection, **not** actual release CI failure-injection or Windows execution. No release dispatch needed or authorized.

### 05: Atomic publication

Executed `python3 /tmp/tbis-phase1-ref-check.py` (exit 0); exact script retained as [07-atomic-publication.py](07-atomic-publication.py). Repeat locally with `python3 .scratch/quality-modernization/evidence/07-atomic-publication.py` (not rerun in this batch).

Script extracts the actual workflow command `git push --atomic origin HEAD:prod "v$VERSION"`, builds an empty-tree commit graph entirely in disposable repositories, and asserts remote refs plus a local-only release marker. Bash `-e` models GitHub's default fail-fast shell; `gh` is a local function, never GitHub or a release. Fixture directory: `/var/folders/q0/tl6cz9pd1dg2sqqm5sqqnxfw0000gn/T/tbis-phase1-refs-wx1se_h9`.

| Scenario | Actual push exit | Asserted outcome |
| --- | --- | --- |
| Fast-forward success | 0 | prod and version tag both equal intended release revision; release marker reached |
| Concurrent divergent prod advance | 1 | prod retains concurrent revision; new tag absent; release marker absent |
| Remote `receive.advertiseAtomic=false` | 128 | “receiving end does not support --atomic push”; prod unchanged; tag absent; release marker absent |

Workflow inspection additionally confirms `gh release create` follows the atomic push in the same fail-fast run block, with no fallback. Real GitHub atomic support not exercised; tested lack of support fails closed. No real remote refs or releases published.

### 06: Documentation

Read both unchanged ADR-0007 targets: Windows status **proposed**, libtailscale **withdrawn**. ADR-0005 remains **superseded** with added historical context. Python local Markdown target check found all **6** ADR-0007 links in the five changed Markdown files exist. `rg -n -i 'tailscale' Cargo.toml Cargo.lock build.rs src scripts .github .gitmodules` found only the preserved submodule metadata and a CGNAT explanatory source comment, not active embedded setup. Historical links/text remain. Warning owner recorded above only after current run emission.

`actionlint .github/workflows/linux.yml .github/workflows/release.yml` exited 0 (no diagnostics). `git diff --exit-code cfbaab6 -- Cargo.toml Cargo.lock .github/workflows/windows.yml` exited 0: dependencies and Windows workflow unchanged.

Final `git diff --check` passed for tracked changes; status/overview and retained-script byte-identity assertions passed. Treating entire untracked ticket files as new with `git diff --no-index --check /dev/null <file>` initially flagged their pre-existing Markdown two-space hard breaks. Those were preserved, not reformatted. The whitespace-only rerun used `git -c core.whitespace=-blank-at-eol diff --no-index --check /dev/null <file>` for PLAN, tickets 01–07 and both evidence files; all passed. This adjustment recognizes existing Markdown syntax, not a weakened behavior assertion.

## Baseline measurements and unavailable evidence

| Required baseline field | Result / provenance |
| --- | --- |
| Host, revision, profile | Above; release, current dirty Phase 1 workspace, app source at cfbaab6 |
| Executable size | `stat -f '%z bytes' target/release/tbis`: **36,964,896 bytes**; fresh app compile confirmed |
| Executable SHA-256 | `shasum -a 256 target/release/tbis`: `b47973485792448d9d9a3c05fcf67463061846b9f8b47682fa250940badf9bdc` |
| Cold Home time to actionable content | **Unavailable**, n=0; no controlled authenticated fixture/session supplied |
| Warm Home time to actionable content | **Unavailable**, n=0; no controlled authenticated fixture/session supplied |
| Idle Home CPU, RSS / footprint | **Unavailable**, n=0; app not launched; no unrelated existing process sampled |
| Available GPU data / power | **Unavailable**, n=0; no native measurement session |
| Library size and fixture conditions | **Unavailable**: no approved fixture dataset, item counts, server/version/latency, art conditions or account/session provided |
| Viewport, theme, display scale, power conditions | **Unavailable for a runtime sample**; no UI session; minimum/desktop viewports not exercised |
| Timing ranges | **Unavailable**; no runtime samples. No speedup/performance claim |

Historical README benchmarks are not measurements of this gate's build and were not substituted. Missing evidence is not a zero or pass. Native macOS compile/unit tests do not verify native Home rendering, playback, Windows cleanup or Linux video.

Baseline completion owner: product owner supplies approved non-private Jellyfin fixture and native macOS tester; tester records server/version, library/item/art workload, fixed viewport/theme/display/power conditions, clear cold/warm definitions, repeated comparable samples with n/ranges, actionable Home timestamps, idle sampling interval CPU/RSS/footprint and available GPU data. Keep credentials, private titles and addresses out of artifacts. No install or real user-data mutation authorized. Record explicitly any unavailable metric rather than inventing it.
