# 91: Bound update downloads and release notes

**What to build:** Oversized release payloads cannot silently consume unbounded memory or proceed to installation.

**Phase:** 8 — Settings, component boundaries and updater recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md)

## Scope

Enforce realistic limits against actual incoming bytes, not only headers. Reuse trusted asset metadata and existing integrity checks; preserve optional notes behavior.

## Acceptance criteria

- [ ] Missing or misleading lengths do not bypass the limit. Failed payloads leave the installed version untouched and clean owned temporary data.
- [ ] Normal archives still pass checksum verification; unavailable or excessive notes do not prevent a valid update check.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The download stops at the size GitHub records for the asset (at most 512 MB), before the checksum. Notes come from the same listing, capped at 64 KB, so they need no second request; the listing is capped at 32 MB.
