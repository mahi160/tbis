# 21: Honor Direct Stream negotiation

**What to build:** A capped request never opens the unchanged static file solely because Direct Stream is supported.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Check actual PlaybackInfo fixtures. Distinguish direct play, server-provided remux and conversion routes; do not invent missing URLs. Keep uncapped behavior.

## Acceptance criteria

- [ ] Direct-play-only, stream-only and conversion-only responses open compatible routes or return a clear unsupported-route error.
- [ ] Reported play method matches the selected route; a static fallback cannot bypass the cap.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
