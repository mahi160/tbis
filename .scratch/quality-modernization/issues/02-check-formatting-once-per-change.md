# 02: Check formatting once per change

**What to build:** A formatting regression is reported on pull requests without a native build.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Use an existing workflow with appropriate triggers; avoid duplicate jobs across the OS matrix.

## Acceptance criteria

- [x] The check reports differences without rewriting files.
- [x] Normal pull requests run it once, including Rust-only edits.

## Handoff

Added one independent `fmt` job to `.github/workflows/linux.yml`, using the existing checkout and stable Rust action patterns with the rustfmt component. It runs `cargo fmt --all -- --check` without native dependency installation or a build, and reports differences without rewriting files. Existing Linux build/test steps and workflow triggers remain unchanged. The unfiltered `pull_request` trigger covers Rust-only edits; the job also runs on the existing push and manual triggers. No formatting jobs were added to other platforms or an OS matrix.

No builds, tests, formatting or Clippy were run. Runtime behavior remains unverified; acceptance boxes are reserved for [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md).

Gate 07 must confirm that a normal pull request, including a Rust-only change, schedules exactly one formatting job per workflow run; that this job is independent of native builds; and that a formatting regression produces a failing check and a diff without changing files. Use a disposable copy for the regression scenario. Confirm already-formatted code passes and existing build/test checks remain intact. Record actual evidence or missing CI coverage. No other open questions.

## Gate 07 decision — 2026-12-15

HOLD — formatted code passes; disposable regression fails with a diff and no rewrite (first criterion satisfied). Source inspection shows one independent formatting job per run and an unfiltered PR trigger, but actual Rust-only PR scheduling evidence is unavailable. Both push and PR triggers may yield two runs for one same-repository PR update; once-per-change intent needs CI-owner resolution. Second criterion remains unverified. Owner: CI maintainer. See [gate evidence](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.

## Hold follow-up — 2026-12-16

**HOLD retained; policy ambiguity resolved.** CI owner explicitly chose **one formatting job per workflow run**, so push/PR cross-event duplication is no longer a blocker and triggers remain unchanged. Read-only GitHub query returned no Linux pull_request runs; current local fmt change has no actual Rust-only PR run evidence. First criterion remains passed; second remains unverified. Owner: CI maintainer. See [follow-up evidence](../evidence/07-hold-followup.md).

## Authorized CI attempt — 2026-12-16

**HOLD, partial progress.** Owner authorized workflow publication and PR creation. [PR #2](https://github.com/mahi160/tbis/pull/2), head 33ba94d, actually ran exactly one independent Formatting job in pull_request run 49833936195; it passed in 13 seconds despite the separate Linux job's later lint failure. Push run also had one passing Formatting job, consistent with the confirmed per-run policy. This PR changes only workflow files: actual Rust-only scheduling remains unverified, so the second checkbox stays open. Prior non-rewriting regression evidence reused. See [authorized CI/baseline evidence](../evidence/07-authorized-ci-baseline.md).

## Rust-only update verification — 2026-12-16

**PASS / done.** Owner authorized the lint fixes and their commit/push to PR #2. Commit `ffca878` changes exactly four `.rs` files relative to `33ba94d`, with no workflow/manifest/lockfile change. Actual pull_request run [49839963613](https://github.com/mahi160/tbis/actions/runs/49839963613) at that head scheduled exactly one independent Formatting job [153570640651](https://github.com/mahi160/tbis/actions/runs/49839963613/job/153570640651), which passed in 16 seconds before the native build completed. This supplies the missing actual Rust-only PR-update scenario. Per-run policy and existing non-rewriting regression evidence retained. Both criteria satisfied; no trigger changes or extra synthetic edit.
