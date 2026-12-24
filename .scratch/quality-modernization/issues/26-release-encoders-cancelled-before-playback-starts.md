# 26: Release encoders cancelled before playback starts

**What to build:** A started encoder is released even if loading is cancelled before FileLoaded.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [23: Reject missing encoder session identifiers](23-reject-missing-encoder-session-identifiers.md), [25: Use the same finalization decisions on quit](25-use-the-same-finalization-decisions-on-quit.md)

## Scope

Separate encoder ownership from whether a Start report was emitted. Reuse existing cleanup on started loads, including when Stop fails.

## Acceptance criteria

- [x] Close, Retry, quality change and quit during buffering release the old encoder once without fabricating Start.
- [x] Direct playback sends no encoder cleanup and a new encoder is never cancelled by an old completion.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/playback.rs`; `stop_transcode` in `src/jellyfin/api.rs` is now public).

- `Playback::finalize` owes `Queued::ReleaseEncoder` for a load that never started but has `item.stream.transcode`. It sends only `DELETE /Videos/ActiveEncodings`: no Start or Stopped.
- Ownership starts when negotiation returns the item, so it also covers a load that failed before `FileLoaded`, including one mpv rejected outright (a harmless extra `DELETE`).
- Started loads are unchanged: Stopped runs the cleanup, even when Stopped fails.
- Close, Retry, quality and episode changes queue the release; quit sends it within its 200 ms budget. Finalize takes the item, so it is released once.
- Cancelling while PlaybackInfo is still pending sends nothing: there is no session ID yet, and no stream URL has reached mpv.

Uncertainty (not verified):

- The `DELETE` can reach the server before it has registered the job for mpv's in-flight stream request, or mpv can request again before it stops. Either could leave a job until the server's idle timeout.
- A release queued by close or replacement uses the detached reporter and may be lost if the app quits at once ([27](27-order-reports-across-playback-replacements.md)).
- Session expiry and logout still drop the Player without finalizing ([31](31-close-pip-when-authentication-expires.md)).

Gate 34 scenarios, on a capped server-URL route with a delayed stream so `FileLoaded` has not arrived, recording requests, session IDs and the server's active encodings:

1. Close, Retry, quality change (including to Original), previous/next and Cmd-Q or window close during buffering: exactly one `DELETE` with the old session ID; no Start, Progress, Stopped or watched; the server job ends.
2. Stream error before `FileLoaded`, then Go back or Retry: one `DELETE`. Repeated close, or quit after close, adds none.
3. Direct play cancelled during buffering: no `DELETE` and no reports.
4. Cancel while PlaybackInfo is still pending: no `DELETE`.
5. Retry or quality change, then let the old requests complete late: the new session ID is never in a `DELETE` and the new stream plays.
6. Started transcode with a failing Stopped: one Stopped, then one `DELETE`.
