# 77: Reuse the poster action pattern in Search and Home

**What to build:** Search and Home poster actions avoid redundant metadata copies without changing behavior.

**Phase:** 7 — Performance and resource usage  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** implemented, awaiting gate

**Blocked by:** [76: Share poster action data in the Library](76-share-poster-action-data-in-the-library.md)

## Scope

Apply the Library approach only where ownership and action semantics match. Preserve recent searches, Next Up resolution and separate wide-card actions.

## Acceptance criteria

- [ ] A Search activation remembers the correct query and opens or plays the correct item.
- [ ] Home actions retain the existing Series fallback and no stale index is captured.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [83: Verify performance with comparable workloads](83-verify-performance-with-comparable-workloads.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation

Search results are shared the same way. Home cards and Hero slides capture ids and look the item up on activation, which also replaces the captured row index from Phase 6.
