# 25: Use the same finalization decisions on quit

**What to build:** Quitting uses the same completion rules as normal close without depending on a detached task surviving exit.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Preserve the bounded quit opportunity and final position. Reuse the finalization decision rather than duplicating the business rules.

## Acceptance criteria

- [ ] Quit during playback reports the current item and position; a completed load retains its watched decision.
- [ ] Quit after normal termination does not duplicate finalization or hang indefinitely.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
