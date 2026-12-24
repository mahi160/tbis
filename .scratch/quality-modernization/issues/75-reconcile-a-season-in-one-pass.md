# 75: Reconcile a season in one pass

**What to build:** Refreshing a long season preserves optimistic changes without repeated scans of the old list.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md)

## Scope

Index the previous Episode data by stable ID once. Keep the existing mutation snapshot and reconciliation rules.

## Acceptance criteria

- [ ] New, removed and reordered Episodes retain the right watched and favorite values.
- [ ] The refresh no longer searches the entire previous list for each incoming Episode.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

The old Episodes are indexed by id once per refresh.
