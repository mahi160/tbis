# 26: Release encoders cancelled before playback starts

**What to build:** A started encoder is released even if loading is cancelled before FileLoaded.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [23: Reject missing encoder session identifiers](23-reject-missing-encoder-session-identifiers.md), [25: Use the same finalization decisions on quit](25-use-the-same-finalization-decisions-on-quit.md)

## Scope

Separate encoder ownership from whether a Start report was emitted. Reuse existing cleanup on started loads, including when Stop fails.

## Acceptance criteria

- [ ] Close, Retry, quality change and quit during buffering release the old encoder once without fabricating Start.
- [ ] Direct playback sends no encoder cleanup and a new encoder is never cancelled by an old completion.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
