# 22: Carry the selected media source through playback

**What to build:** When negotiation selects another source, playback and reports consistently refer to it.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [21: Honor Direct Stream negotiation](21-honor-direct-stream-negotiation.md)

## Scope

Trace alternate source selection through load, reporting and dependent subtitle or tile requests. Reject an incompatible fallback rather than mixing metadata.

## Acceptance criteria

- [ ] A second offered source is used consistently even when it is not first.
- [ ] Original-source playback still works and sidecars belong to the selected source.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
