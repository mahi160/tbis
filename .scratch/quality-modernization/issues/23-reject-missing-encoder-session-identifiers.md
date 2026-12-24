# 23: Reject missing encoder session identifiers

**What to build:** An unusable negotiated encoder session fails before starting playback.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [21: Honor Direct Stream negotiation](21-honor-direct-stream-negotiation.md)

## Scope

Validate required session identifiers at negotiation, not in every downstream caller. Scope this to routes requiring an encoder identity.

## Acceptance criteria

- [x] Missing or blank required identifiers produce an actionable error and no empty-ID cleanup request.
- [x] Direct Play with no server-issued session remains valid.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`negotiate_stream` in `src/jellyfin/api.rs`). On the server-URL route (Direct Stream or Transcode), a missing, null or whitespace-only `PlaySessionId` now fails the load with "Server sent no playback session. Retry, or pick Original quality". It previously became an empty string in reports and in `DELETE /Videos/ActiveEncodings`. No stream opens, so there are no reports and no cleanup request. Direct play returns before the check and keeps the client's own session ID.

Uncertainty: in jellyfin v10.10.7, `GetPlaybackInfo` sets `PlaySessionId` whenever it returns a source (source inspection), so the failure needs a controlled response.

Gate 34 scenarios, capped, with controlled PlaybackInfo responses:

1. `TranscodingUrl` route with `PlaySessionId` absent, null, `""` and `"  "`, for both Direct Stream and Transcode flags: load error with that text, no stream request, no Start/Progress/Stopped, no `DELETE`, including after closing the Player.
2. From that error, Retry with a valid ID plays; choosing Original quality plays the static file.
3. Direct play response without `PlaySessionId`: static file plays; reports carry a non-empty client session ID; no `DELETE`.
4. Valid ID on the server-URL route: reports and `DELETE` carry it unchanged.
