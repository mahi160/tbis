# 25: Use the same finalization decisions on quit

**What to build:** Quitting uses the same completion rules as normal close without depending on a detached task surviving exit.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Preserve the bounded quit opportunity and final position. Reuse the finalization decision rather than duplicating the business rules.

## Acceptance criteria

- [x] Quit during playback reports the current item and position; a completed load retains its watched decision.
- [x] Quit after normal termination does not duplicate finalization or hang indefinitely.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/playback.rs`, `src/player/mod.rs`, `src/app.rs`).

- `quit_report` now calls `Playback::finalize`, so quit follows the same Stopped and watched rules as close. It consumes the load: the second quit path gets nothing, and later progress or mpv events send nothing.
- The queued reporter and quit share `Queued::send`. Quit still awaits its own requests through `on_app_quit`, not the detached reporter, and now logs their failures.
- The quit opportunity is unchanged: GPUI waits at most `SHUTDOWN_TIMEOUT` (200 ms in gpui-pre 0.3.9, source inspection) for all quit handlers together.

Not covered:

- Stopped, encoder cleanup and watched run in that order within the 200 ms, so a slow server can lose the later ones, as before.
- Reports already queued by an earlier close or replacement still depend on the detached reporter and may be lost, or arrive after the quit report, if the app quits at once ([27](27-order-reports-across-playback-replacements.md)).
- An encoder negotiated for a load that never started is not released on quit ([26](26-release-encoders-cancelled-before-playback-starts.md)).

Gate 34 scenarios, recording report order, position, session ID and request count:

1. Cmd-Q, window close (red button or platform equivalent) and Ctrl-Q where bound, during playback, paused and in PiP: exactly one Stopped with the current item and position, plus encoder cleanup on a server-URL route; no watched; no Progress after it.
2. Quit through the unsaved mpv-settings dialog: nothing is sent while it is open or after Cancel, and playback keeps reporting; Discard reports once.
3. Quit after a normal close, at the end of a Movie, and while the next load is still opening: no second finalization; the app exits.
4. Watched: end a Movie or use Skip Credits and quit at once: at most one watched request per completed load, and none for the unfinished replacement.
5. Unresponsive or failing reporting endpoint: the app still exits within the shutdown budget; a failure that returns is logged without credentials.
