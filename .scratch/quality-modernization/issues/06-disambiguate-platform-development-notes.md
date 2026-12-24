# 06: Disambiguate platform development notes

**What to build:** Contributors can distinguish the two ADRs numbered 0007 and tell which Tailscale experiments are active.

**Phase:** 1 — Development environment and baseline  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** None (can start immediately)

## Scope

Preserve historical decisions and existing links; disambiguate by title rather than rewriting history. Record the transitive Rust compatibility warning only if still present.

## Acceptance criteria

- [x] Platform notes distinguish native build requirements from experiments.
- [x] Any warning note identifies its upstream owner without changing dependency versions.

## Handoff

Added README platform development notes linking both ADRs numbered 0007 by their distinct titles and separating current native prerequisites from the withdrawn libtailscale and superseded tailscale-rs experiments. Qualified Windows ADR references in `docs/windows.md`, ADR-0001 and ADR-0008 by title. Added a historical-status notice to ADR-0005 linking the specific withdrawn libtailscale decision. No ADRs were renumbered, existing links and historical decision text were preserved, and tickets 01–05 changes were left intact.

Inspection evidence: `Cargo.toml`, `Cargo.lock`, `build.rs`, `src/`, `scripts/` and `.github/` have no Tailscale build/runtime references; `.gitmodules` still retains `vendor/libtailscale`. The libtailscale ADR already records withdrawal on every platform. No dependency, source or workflow changes were made.

Warning uncertainty: the existing `target/.future-incompat-report.json` reports `block 0.1.6`'s “static of uninhabited type” warning and identifies upstream owner `SSheldon/rust-block`; `Cargo.lock` still includes that transitive package. This cached report does not establish that the warning still occurs on the current toolchain/revision, so no current-warning claim was added to contributor documentation. Gate 07 must confirm from its actual run and, only if reproduced, record the package, upstream owner and diagnostic without changing dependency versions.

No builds, tests, formatting or Clippy were run. [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md) must confirm the titled links resolve to the intended unchanged ADR paths, historical statuses remain accurate, and native build instructions do not require the inactive Tailscale experiments. Complete the warning check above and record evidence or missing coverage before ticking acceptance criteria.

## Gate 07 decision — 2026-12-15

PASS — both criteria satisfied: six ADR-0007 links resolve, titles/statuses distinguish proposed Windows architecture from withdrawn/superseded embedded experiments; current setup does not use them. Actual gate Cargo runs emit the block 0.1.6 compatibility notice; report identifies SSheldon/rust-block and “static of uninhabited type.” Current notice vs stored diagnostic provenance is documented; no dependency versions changed. Maintainer/ticket 98 owns downstream tracking. See [gate evidence](../evidence/07-verification.md).

Implementation handoff above is historical; this decision supersedes its pending-verification statements.
