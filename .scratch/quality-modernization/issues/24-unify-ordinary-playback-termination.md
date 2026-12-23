# 24: Unify ordinary playback termination

**What to build:** Closing or replacing one load produces one finalization decision with the last valid position.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Start with ordinary close, Retry, quality replacement and episode changes. Preserve the load identity, completion reason and reporting obligations; do not redesign mpv or UI.

## Acceptance criteria

- [ ] Each started load queues at most one Stop; only completed loads request watched status.
- [ ] A repeated close or stale load event cannot finalize the replacement. Keep the existing quit fallback until migrated.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
