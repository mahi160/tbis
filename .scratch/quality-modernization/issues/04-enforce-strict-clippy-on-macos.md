# 04: Enforce strict Clippy on macOS

**What to build:** macOS-specific warnings are caught before publishing a release.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Reuse the existing macOS environment after native prerequisites are configured. Avoid a second bundle build.

## Acceptance criteria

- [x] The macOS lint step fails on warnings and uses locked dependencies.
- [x] Publication cannot bypass a failed check; Windows coverage remains unchanged.

## Handoff

Updated `.github/workflows/release.yml` to request the Clippy component from the existing stable Rust action and run `cargo clippy --release --all-targets --locked -- -D warnings` after tests and before bundling in the macOS job. It reuses the configured Homebrew prerequisites and libarchive `PKG_CONFIG_PATH`; no second bundle build was added. Existing tests, bundle/package steps, publication dependencies, Windows coverage and tickets 01–03 changes remain unchanged.

Inspection evidence: `publish` already requires `[prepare, macos, windows]`; the new lint step has no failure suppression or conditional bypass. A failing Clippy step therefore fails the required macOS job and blocks publication through this workflow. No builds, tests, formatting or Clippy were run. Actual native lint results and CI failure propagation remain unverified; acceptance boxes are reserved for the gate.

[07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md) must run the strict command in the documented macOS environment and confirm Clippy availability, locked dependencies and warnings-as-errors behavior. Review the workflow dependency chain to confirm a failed lint prevents bundling and publication, without dispatching a real release; record inspection versus execution evidence explicitly. Confirm only one bundle invocation remains and Windows lint/test coverage is unchanged. Record any dependency compatibility warnings or missing native/CI evidence. No other open questions.

## Gate 07 decision — 2026-12-15

PASS — documented native macOS strict command passed; disposable warning-as-error regression failed as intended. Both criteria satisfied through native command execution plus inspection of success-only step ordering and required macOS publication dependency. One bundle invocation; Windows workflow unchanged. Actual release CI failure injection and Windows native execution were not performed or inferred. See [gate evidence](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.
