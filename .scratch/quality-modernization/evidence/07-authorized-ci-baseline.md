# Ticket 07 — authorized CI and isolated baseline attempt

**Latest follow-up:** [Linux lint resolution](07-linux-lint-resolution.md). Owner-authorized Rust-only fixes at ffca878 passed actual PR formatting and native build/91 tests/strict Clippy. Tickets 02/03 are now PASS; gate 07 remains HOLD for the runtime baseline. The record below preserves the preceding attempt.

**2026-12-16. Decision: HOLD. Phase 2 remains blocked.** This supersedes earlier claims that actual PR/native strict-Clippy execution and a matching isolated runtime session were unavailable; it does not replace the earlier passing evidence.

## Authorization and preservation

After the previous hold, the owner explicitly said **“do them”** in response to the proposed workflow commit/push/PR and local release build with a separate guest session. Performed only that scoped publication and build/session work. No merge, tag, workflow dispatch, release, app installation or dependency-version change. Existing GitHub Actions setup steps ran automatically on push/PR; no separate host provisioning or local software installation occurred.

Started on `astra-review`, HEAD `cfbaab612c9669c4bf491722731713473ac67139`, with the previously recorded seven-file product diff and untracked scratch backlog. Remote main was the same SHA. Created `ticket-07-ci-evidence`, committed **only** `.github/workflows/linux.yml` and `.github/workflows/release.yml` as `33ba94dbd041e801bc148b389290825d4d148f51`, pushed that new branch, and opened [PR #2](https://github.com/mahi160/tbis/pull/2) against main. The five documentation edits remain uncommitted; scratch evidence was not published. No app Rust edits. Dependency diff checks passed for both the commit and working tree.

Actual publication commands:

```sh
git switch -c ticket-07-ci-evidence
git add -- .github/workflows/linux.yml .github/workflows/release.yml
git diff --cached --check
git diff --cached --stat
git commit -m "ci: enforce formatting and strict native lint gates"
git push --set-upstream origin ticket-07-ci-evidence
gh pr create --repo mahi160/tbis --base main --head ticket-07-ci-evidence --title "ci: enforce formatting and strict native lint gates" --body-file /tmp/tbis-07-pr-body.md
```

All succeeded. PR body subsequently updated with actual CI results using `gh pr edit 2 --repo mahi160/tbis --body-file /tmp/tbis-07-pr-body.md`. Body contains no guest-session details, private server locator or scratch evidence.

## Actual PR formatting evidence — partial ticket 02 acceptance

[PR run 49833936195](https://github.com/mahi160/tbis/actions/runs/49833936195), head SHA `33ba94dbd041e801bc148b389290825d4d148f51`, event **pull_request**:

- Exactly **one** Formatting job, [153549098622](https://github.com/mahi160/tbis/actions/runs/49833936195/job/153549098622), passed in **13 s**.
- Checkout, stable Rust/rustfmt and `cargo fmt --all -- --check` passed without native dependency setup/build in that job.
- Independent Linux build/test job ran concurrently. Its later lint failure did not prevent Formatting from running/passing.
- The automatic [push run 49833848207](https://github.com/mahi160/tbis/actions/runs/49833848207) also had one passing Formatting job (9 s). This is expected under the owner-confirmed **per-workflow-run** policy, not a reopened duplication blocker. Push build/test job concluded failure; its logs were not separately diagnosed.
- PR contains only workflow edits, **not a Rust-only edit**. Actual Rust-only PR/update scheduling remains unverified. Do not convert this evidence into a claim about a scenario not run. No contrived Rust edit or second PR was published.

Ticket 02 remains HOLD only for that remaining scenario; prior format-regression/non-rewriting checks are retained.

## Native Linux strict Clippy — actual failure, not missing execution

PR job [153549099575](https://github.com/mahi160/tbis/actions/runs/49833936195/job/153549099575): native hosted **Ubuntu 24.04.5**, image `ubuntu-24.04` version `20261129.29.1`; rustc host **x86_64-unknown-linux-gnu**.

| Actual workflow command | Result |
| --- | --- |
| `sudo sh scripts/setup-linux-deps.sh` | PASS using unchanged existing setup |
| `rustup toolchain install 1.99.1 --profile minimal --component clippy` | PASS |
| `rustup default 1.99.1`; `rustc -Vv` | PASS, Rust **1.99.1 (58cf8f9c3 2026-10-13)**, LLVM 23.1.1 |
| `cargo build --release --locked` | PASS, **6m 24s**, two app dead-code warnings |
| `cargo test --release --locked` | PASS, **90 passed / 0 failed / 0 ignored / 0 measured / 0 filtered**; test execution **30.03 s**, compilation **9.29 s**; same two warnings |
| `cargo clippy --release --all-targets --locked -- -D warnings` | **FAIL, exit 101**, both bin and bin-test compilation fail |

Strict command produced three errors:

1. `src/now_playing.rs:17`: `RemoteCommand` variants never constructed. Log explicitly says **`-D dead-code` implied by `-D warnings`**.
2. `src/platform/linux/power.rs:16`: tuple field `0` of `Awake` never read. This field holds a release sender; do not blindly follow compiler advice to remove it and break the inhibit lifetime.
3. `src/platform/linux/video/mod.rs:22`: **`clippy::large_enum_variant`**, `Surface::Wayland` at least **216 bytes**, `X11` at least **0**; log explicitly says **`-D clippy::large-enum-variant` implied by `-D warnings`**.

No new suppression, relaxed command or dependency upgrade. These are actual app errors, not block compatibility or Cargo manifest notices. Current native lint cleanliness is HOLD, owned by ticket 03/Linux maintainer (repository owner); actual warnings-as-errors enforcement and Clippy availability are now verified. This execution reuses the authorized workflow setup and replaces the need to provision another runner. Fixes/new source publication were not part of the narrowly described workflow-publication action; no speculative source fixes made in this attempt.

Read-only evidence commands included:

```sh
gh run list --repo mahi160/tbis --branch ticket-07-ci-evidence --limit 6 --json databaseId,event,headSha,status,conclusion,url
gh run view 49833936195 --repo mahi160/tbis --json jobs,event,headSha,url
gh pr checks 2 --repo mahi160/tbis
gh run view 49833936195 --repo mahi160/tbis --job 153549099575 --log
gh run view 49833848207 --repo mahi160/tbis --json status,conclusion,jobs
```

Log retrieval succeeded and decisive lines were inspected. One `gh run watch ... --interval 20 --exit-status` was bounded at 240 seconds and timed out while the run was still active; final completed failure was obtained separately, not inferred from the timeout. Intermediate `gh pr checks` exit 8 meant checks pending. No dispatch or rerun requested.

## Matching native macOS release artifact

Rebuilt because the previous workspace `target/` was absent, not to repeat the unchanged full Cargo batch. Existing installed prerequisites reused:

```sh
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cargo build --release --locked
stat -f '%z bytes' target/release/tbis
shasum -a 256 target/release/tbis
```

Build ran detached with output in `/tmp/tbis-07-release-build.log` and explicit `TBIS_BUILD_EXIT=0`. **PASS**, Cargo duration **2m 10s**, actual **`Compiling tbis v0.6.0`** confirmed. Artifact **36,964,896 bytes**, SHA-256 **`b47973485792448d9d9a3c05fcf67463061846b9f8b47682fa250940badf9bdc`**, exactly matching the earlier gate artifact. HEAD is now `33ba94d`; app source and locked dependencies are unchanged from cfbaab6. Host remains macOS **27.2.1 / 26B131**, arm64 / Apple M4, Rust **1.100.1**, release profile.

**Current build emissions:** unused manifest dependency `zip` and Cargo's future-incompatibility notice for **block 0.1.6** both reproduced. Stored diagnostic provenance remains the earlier report, upstream **SSheldon/rust-block**, “static of uninhabited type”; no fresh detailed report claimed. Maintainer/ticket 98 owns downstream tracking. No dependency removal or upgrade.

## Approved isolated guest Home observations

Verified installed `dirs 6.0.0`/`dirs-sys 0.5.0` implementation: macOS data/cache paths derive from `HOME`, which the installed implementation honors. Repository `src/support_dir.rs` puts an unbundled executable's data under that HOME's `Library/Application Support/tbis-dev`.

Created a new `mktemp -d /tmp/tbis-07-home.XXXXXX` directory, mode **0700**, and launched the freshly built executable using **only that child's HOME override**, stdout/stderr discarded. No config copied or saved credentials read. Actual isolated HOME: `/private/tmp/tbis-07-home.Ldjn2r`; actual new executable PID **50310**. Existence-only check confirmed its own `Library/Application Support/tbis-dev/config.json`; contents were **not** read. Installed app PID 23868 was left untouched.

Owner explicitly confirmed **“Guest Home is ready in the new window”** after being asked to log in themselves. Approval remains metrics-only. No titles/art screenshots, passwords/tokens or private locator recorded in evidence; no playback/account mutation. A read-only unauthenticated public-info request to the owner-supplied server returned Jellyfin **12.2.0**; only the version was retained.

Conditions:

- Owner-confirmed Home, no requested interaction during the 30-second sample; automatic Home animation/network activity was not disabled. This measures **input-idle Home**, not guaranteed rendering/network quiescence.
- Native Accessibility query selected process by PID, not by app name. Window origin **343,254**, size **1024 × 643** logical coordinates.
- `pmset -g batt`: **Battery Power**. Safe filtered `system_profiler SPDisplaysDataType -json`: Apple M4 GPU, main display online; runtime GPU utilization and display scale/resolution not obtained.
- Fresh profile defaults expected, but exact theme, Home layout/art load state and library counts were not independently captured. Installed app remained running; background host workload was not controlled. Do not claim a fully controlled comparison or performance improvement.

### Actual measurement method and samples

Python used `subprocess.check_output(['ps','-p','50310','-o','time=,rss='])` for cumulative process CPU time and RSS, with monotonic timestamps. Took one initial sample then **six** samples after `time.sleep(5)` each. CPU percent is **100 × delta cumulative CPU seconds / delta actual monotonic seconds**, normalized to **one logical CPU**, not `ps %CPU` averages. RSS is KiB, not physical footprint. Initial RSS **559,776 KiB**.

| Interval ending UTC | Actual interval (s) | CPU (% of one CPU) | RSS (KiB) |
| --- | --- | --- | --- |
| 15:36:03.766 | 5.008 | 41.135 | 559776 |
| 15:36:08.772 | 5.006 | 39.751 | 575504 |
| 15:36:13.781 | 5.009 | 37.935 | 567248 |
| 15:36:18.789 | 5.008 | 42.134 | 567248 |
| 15:36:23.797 | 5.008 | 39.733 | 567296 |
| 15:36:28.803 | 5.006 | 42.149 | 556496 |

**n=6 intervals**, approximately **30.045 s** total. CPU range **37.935–42.149%**, whole-window CPU **40.473%**. RSS range **556,496–575,504 KiB** (approximately **543.5–562.0 MiB**). These are first measured observations of the matching isolated guest build, not the earlier rejected installed-app samples. CPU activity is an observation, not a diagnosed regression or an authorized performance fix.

Still missing: cold/warm time to **actionable Home** (each **n=0**, no reliable actionable-content timestamp collected); repeated controlled launch conditions/cache definitions; Library size/item counts; workload/art coverage and network/server conditions beyond public version; exact theme/display scale; physical footprint and runtime GPU utilization. No historical README numbers substituted. Owner/native macOS tester owns completing comparable conditions and timings; do not count source compilation or manual login time as Home loading time.

The isolated app/profile remains open for the owner. Its newly saved guest session is private local state, not an artifact to publish; directory is 0700. No credentials were read or copied. No process killed or profile removed without authorization.

## Final gate decisions

| Ticket | Decision | Remaining requirement |
| --- | --- | --- |
| 01 | PASS retained | Existing native macOS setup/tests reused |
| 02 | HOLD / partial progress | Actual PR Formatting passed once per run; actual Rust-only update scenario still absent |
| 03 | HOLD / actual native failure | Enforcement verified; fix three app lint errors and obtain passing affected native evidence |
| 04 | PASS retained | Native macOS strict lint + publication-chain inspection reused; no release run claimed |
| 05 | PASS retained | Disposable atomic scenarios reused; no real tag/release |
| 06 | PASS retained | Prior docs evidence reused; current block/zip emissions distinguished above |
| 07 | HOLD / partial baseline | Matching isolated guest Home CPU/RSS measured; required cold/warm timings and controlled fixture conditions incomplete |

Final tracked diff review confirms the published commit has only the two authorized workflow files; five pre-existing doc edits retained. `git diff --check`, commit and working-tree dependency-diff checks passed. No unchanged fmt/test/Clippy macOS batch repeated. Stop; do not start Phase 2.
