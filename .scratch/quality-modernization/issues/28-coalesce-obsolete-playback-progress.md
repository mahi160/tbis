# 28: Coalesce obsolete playback progress

**What to build:** A slow server receives the newest useful position without a growing backlog of obsolete positions.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [27: Order reports across playback replacements](27-order-reports-across-playback-replacements.md)

## Scope

Merge only superseded progress for the same session between lifecycle boundaries. Preserve meaningful pause transitions and terminal events.

## Acceptance criteria

- [x] A burst during a delayed request retains bounded pending progress and eventually reports the latest position.
- [x] Start, Stop and watched events are not dropped or reordered across loads.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/report.rs`).

- The queue task now takes new messages while a request is in flight and merges them into its own pending list (`enqueue`). The request in flight is never changed.
- A new Progress replaces the waiting one with the same pause state, so at most two wait per load: the newest, and the other side of the last pause or resume. The newest is always sent last.
- A Stopped drops its load's waiting Progress, which it supersedes. So quit waits for the request in flight, not a progress backlog.
- Merging stops at any other message and never crosses loads. Start, Stopped, watched, encoder release and the flush marker are not dropped or reordered.

Tradeoffs:

- Intermediate pause toggles during one slow request are never reported.
- If a Stopped fails, the server keeps the last position delivered; the dropped Progress might have been newer.
- Only Progress is bounded. Repeated replacements against a slow server still queue each load's lifecycle messages.

Gate 34 scenarios, recording server arrival order, `PlaySessionId`, position and `IsPaused` (`enqueue` is a pure function and can also be tested directly):

1. Hold one report response (under the 30 s idle timeout) across two or more 10 s ticks: one Progress follows, with the latest position.
2. Hold a response and toggle pause many times: at most two Progress follow, with different `IsPaused`; the last matches the current state.
3. Hold a response, pause then resume: paused then playing arrive in that order.
4. With Progress pending, Retry or go to the next Episode: old Stopped (no pending Progress before it), watched if completed, then new Start; every one arrives.
5. With Progress pending, quit: the request after the one in flight is Stopped.
6. Fail a Progress request: later messages are still sent and merged.
