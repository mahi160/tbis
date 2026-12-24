# 03: Enforce strict Clippy on Linux

**What to build:** Linux-specific warnings fail the Linux quality check.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Follow the existing Windows lint policy using the Linux job’s toolchain and native dependencies.

## Acceptance criteria

- [x] Locked, all-target linting treats warnings as errors.
- [x] The current build and test checks remain intact.

## Handoff

Updated `.github/workflows/linux.yml` to install the Clippy component with its existing pinned Rust 1.99.1 minimal toolchain. Added `cargo clippy --release --all-targets --locked -- -D warnings` after the existing tests, following Windows' locked, all-target, warnings-as-errors policy and the phase protocol's release profile. It reuses the Linux job's native dependencies and fails the job on a nonzero exit. Existing build/test commands, formatting job and triggers remain unchanged; Windows and ticket 01 documentation were not modified.

No builds, tests, formatting or Clippy were run. Inspected the workflow diff and confirmed the component installation flag via `rustup toolchain install --help`. Linux execution and current lint cleanliness remain unverified; acceptance boxes are reserved for the gate.

[07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md) must confirm Clippy installs on the pinned toolchain and run the strict command on Linux with the existing native setup. Confirm warnings produce a failing job without suppression, locked/all-target coverage is retained, and the original build/test checks and independent formatting job remain intact. Record actual Linux evidence, any toolchain/dependency compatibility warnings, and missing coverage. No other open questions.

## Gate 07 decision — 2026-12-15

HOLD — strict locked/all-target/warnings-as-errors command and Clippy component are present; existing build/test checks are intact (second criterion satisfied). Required native Ubuntu 24.04 x86-64 / pinned Rust 1.99.1 install and lint execution are unavailable, so first criterion is not verified natively. macOS success is not Linux evidence. Owner: Linux CI maintainer. See [gate evidence](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.

## Hold follow-up — 2026-12-16

**HOLD retained; partial native evidence obtained.** Read-only retrieval of native Ubuntu 24.04.5 x86-64 run 46576786233 at exact HEAD cfbaab6 confirms Rust 1.99.1 installation and successful locked release build plus **90/90 Linux tests**. It predates the local workflow changes and has no Clippy installation/step. Both build and test emitted app dead-code warnings in `src/now_playing.rs:17` and `src/platform/linux/power.rs:16`; strict lint may fail, but was not executed. Linux maintainer owns diagnosis/fix and current strict native evidence without blanket suppression. No native runner was supplied or provisioned. First criterion remains unverified. See [follow-up evidence](../evidence/07-hold-followup.md).

## Authorized native CI attempt — 2026-12-16

**HOLD for current app lint failures; enforcement criteria now verified.** [PR #2 run 49833936195](https://github.com/mahi160/tbis/actions/runs/49833936195), Ubuntu 24.04.5 x86-64 / Rust 1.99.1, installed Clippy successfully, passed locked release build and **90/90 tests**, then ran the exact strict command and failed **exit 101**. Errors: RemoteCommand dead variants (`src/now_playing.rs:17`), unread Awake guard field (`src/platform/linux/power.rs:16`), and `clippy::large_enum_variant` (`src/platform/linux/video/mod.rs:22`). Logs explicitly confirm warnings-as-errors; no suppression added. Both acceptance checkboxes now have execution evidence, but gate 07 cannot pass a failing current native quality job. Linux maintainer/repository owner owns minimal app fixes and affected native reruns. No app source/dependency changes in this attempt. See [authorized CI/baseline evidence](../evidence/07-authorized-ci-baseline.md).

## Authorized lint resolution — 2026-12-16

**PASS / done.** Owner authorized the three fixes and Rust-only commit/push `ffca878` to PR #2. Linux remote commands are uninhabited until a backend exists; the named `_release` field preserves guard ownership and has a passing lifetime test; the Wayland surface variant is boxed. No new lint suppression or dependency changes. Actual [PR run 49839963613](https://github.com/mahi160/tbis/actions/runs/49839963613), native Ubuntu 24.04.5 x86-64 / Rust 1.99.1, passed Clippy setup, locked release build, **91/91 tests** (one new Linux guard test), and `cargo clippy --release --all-targets --locked -- -D warnings`. Earlier exit-101 native evidence proves enforcement; current success proves lint cleanliness. Both criteria satisfied. No Linux desktop playback claim. See [resolution evidence](../evidence/07-linux-lint-resolution.md).
