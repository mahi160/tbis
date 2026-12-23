# 31: Close PiP when authentication expires

**What to build:** A server rejection during PiP returns to sign-in without an orphaned player window.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Include session expiry in the playback teardown path. Preserve track and volume state, restore window appearance and avoid reentrant logout on a rejected report.

## Acceptance criteria

- [ ] A 401 during PiP removes the secondary window and restores usable sign-in.
- [ ] Normal close, fullscreen exit and subsequent playback still work.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
