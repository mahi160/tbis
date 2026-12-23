# 28: Coalesce obsolete playback progress

**What to build:** A slow server receives the newest useful position without a growing backlog of obsolete positions.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [27: Order reports across playback replacements](27-order-reports-across-playback-replacements.md)

## Scope

Merge only superseded progress for the same session between lifecycle boundaries. Preserve meaningful pause transitions and terminal events.

## Acceptance criteria

- [ ] A burst during a delayed request retains bounded pending progress and eventually reports the latest position.
- [ ] Start, Stop and watched events are not dropped or reordered across loads.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
