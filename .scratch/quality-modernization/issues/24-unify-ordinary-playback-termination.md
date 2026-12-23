# 24: Unify ordinary playback termination

**What to build:** Closing or replacing one load produces one finalization decision with the last valid position.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Start with ordinary close, Retry, quality replacement and episode changes. Preserve the load identity, completion reason and reporting obligations; do not redesign mpv or UI.

## Acceptance criteria

- [x] Each started load queues at most one Stop; only completed loads request watched status.
- [x] A repeated close or stale load event cannot finalize the replacement. Keep the existing quit fallback until migrated.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/playback.rs`, `src/player/mod.rs`).

- `Playback::finalize` is the one decision for a load that is closed or replaced: at most one Stopped (only if it started), then watched (only if it completed: end of file, Play now/Enter, Skip Credits into the next Episode). Close, Retry, quality change and Episode changes all go through `end_current`, which queues its result.
- Finalizing drops the load's item, mpv load ID and pending fetch. A repeat close therefore queues nothing, and late mpv events for that load are ignored (before, they could still act on a closing Player).
- The position is set to the requested start when mpv is asked to load, so ending before the first time update reports the resume point rather than 0. Start now carries it too.
- End of file with unknown duration keeps the last reported position instead of 0.
- No Progress is queued before Start. Before, the 10 s timer could send one for a load still opening.

The quit fallback (`quit_report`) is unchanged; it returns nothing for a finalized load.

Not covered:

- A load that fails mid-play is finalized only on Retry or close; Progress continues until then, as before ([29](29-protect-resume-position-on-premature-termination.md) covers premature ends).
- Quit keeps its own copy of the rules and its own send path ([25](25-use-the-same-finalization-decisions-on-quit.md)).
- An encoder negotiated for a load that never started is not released ([26](26-release-encoders-cancelled-before-playback-starts.md)); `finalize` drops that item.
- Old Stopped and new Start still use separate queues ([27](27-order-reports-across-playback-replacements.md)).
- Session expiry and logout drop the Player without finalizing ([31](31-close-pip-when-authentication-expires.md)).

Gate 34 scenarios, recording report order, position and session ID:

1. Close by Back, error Go back and end of a Movie: one Stopped with the last position; watched only for the end of file.
2. Retry, quality change, previous/next (keys, media keys, PiP buttons), Play now/Enter, Skip Credits and Autoplay: one Stopped for the old load; watched only for Play now/Enter, Skip Credits and end of file.
3. Close or replace before the file loads, including after more than 10 s: no Start, Progress, Stopped or watched.
4. Resume an item and close or Retry before the position first updates: Start, Stopped and the reload use the resume point.
5. Double-click Back, repeat Next quickly, and replace a file at its end: no second Stopped, and the replacement is neither stopped nor marked watched.
6. Cmd-Q and window close during playback still report once; quitting after a normal close sends nothing more.
