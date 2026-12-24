# 01: Document the working macOS build environment

**What to build:** A developer can build from a fresh shell using the same prerequisites as Release CI.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Match the existing Homebrew mpv, pkgconf and libarchive discovery setup; preserve any existing search path.

## Acceptance criteria

- [x] Instructions cover the release build and locked tests without relying on shell customizations.
- [x] No hardcoded Homebrew prefix or global linking is required.

## Handoff

Updated `README.md` with Release CI's `brew install mpv pkgconf` prerequisites and libarchive `PKG_CONFIG_PATH` discovery via `brew --prefix libarchive`, preserving any existing search path. Added explicit release build and locked test commands; retained run and bundle instructions. No dependencies, build scripts or workflows changed.

Inspection evidence: `.github/workflows/release.yml` supplies the same discovery path through `GITHUB_ENV`; `build.rs` probes mpv through pkg-config. No builds, tests, formatting, Clippy or screenshots were run. Fresh-shell execution remains unverified; acceptance boxes are reserved for the gate.

[07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md) must exercise the documented setup on macOS from a fresh shell, confirm libarchive discovery and successful `cargo build --release --locked` and `cargo test --release --locked`, and confirm an existing `PKG_CONFIG_PATH` is preserved. Verify both unset and populated search paths without global linking or hardcoded Homebrew paths, and record actual results and any dependency compatibility warnings. No other open questions.

## Gate 07 decision — 2026-12-15

PASS — fresh-shell native macOS discovery, build and 95 tests passed; populated and unset paths verified. Both criteria satisfied. Existing prerequisites reused, not installed. See [gate evidence](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.
