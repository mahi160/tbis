# 23: Reject missing encoder session identifiers

**What to build:** An unusable negotiated encoder session fails before starting playback.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [21: Honor Direct Stream negotiation](21-honor-direct-stream-negotiation.md)

## Scope

Validate required session identifiers at negotiation, not in every downstream caller. Scope this to routes requiring an encoder identity.

## Acceptance criteria

- [ ] Missing or blank required identifiers produce an actionable error and no empty-ID cleanup request.
- [ ] Direct Play with no server-issued session remains valid.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
