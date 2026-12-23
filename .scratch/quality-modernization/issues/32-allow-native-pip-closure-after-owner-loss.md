# 32: Allow native PiP closure after owner loss

**What to build:** The native close control never traps a user in an ownerless PiP window.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Check weak owner availability before vetoing native closure. Preserve surface transfer when the owner exists.

## Acceptance criteria

- [ ] Native close succeeds when the owner is gone.
- [ ] With a live owner the video returns to the main player once.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
