# 98: Assess dependency maintenance separately

**What to build:** Identify whether the transitive Rust compatibility warning actually warrants an upgrade.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md), [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)

## Scope

Use baseline evidence and current locked ownership. Record the upstream chain, scope and a minimal follow-up here; no version edits or dependency installation.

## Acceptance criteria

- [ ] Distinguish a current build failure from a future compatibility notice and identify affected platforms.
- [ ] Recommend defer or a separately scoped upgrade with verification requirements. Never regenerate the lockfile in this investigation.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

**Notice, not a failure.** `block 0.1.6` declares a static of an uninhabited type (`src/lib.rs:64`), which a future Rust will reject. Builds pass today.

**Chain:** `gpui-kit 0.8.0` → `gpui-pre-platform` → `gpui-pre-macos 0.3.9` → `cocoa 0.26.1` / `metal 0.33.0` → `block`. **macOS only:** `cargo tree` finds no path for the Linux or Windows targets.

**Recommendation: defer.** It should go with a gpui-kit upgrade, scoped on its own and verified by a macOS build and playback, PiP and window checks. Whether a newer gpui-kit drops it is unchecked.

**Watch:** `release.yml` builds with floating `stable`, while pull-request CI pins 1.99.1. If stable turns the notice into an error, releases break first. Pinning the release toolchain would prevent that surprise.
