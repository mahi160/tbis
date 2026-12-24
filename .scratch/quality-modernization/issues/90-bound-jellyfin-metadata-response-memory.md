# 90: Bound Jellyfin metadata response memory

**What to build:** Malformed oversized responses fail cleanly instead of growing until memory exhaustion.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Use measured workload evidence for Library and history payloads. Bound actual decoded bytes even without a trustworthy length. Separate small endpoint needs from large collections.

## Acceptance criteria

- [ ] Declared and streamed oversize responses fail with sanitized actionable errors; valid large workloads and cancelled reads remain supported.
- [ ] No arbitrary cutoff is applied to an unmeasured large collection. Record any unresolved limits for owner decision.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

`body::read_limited` counts the bytes received. Metadata is capped at 32 MB. **Open for the owner:** whole-Library and watch-history responses stay unbounded until ticket 80's measurements exist, and images (artwork, posters) are not covered.
