# 27: Order reports across playback replacements

**What to build:** A delayed Stop from an old load cannot arrive after the next Start due to separate local queues.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [25: Use the same finalization decisions on quit](25-use-the-same-finalization-decisions-on-quit.md)

## Scope

Keep one ordering authority per player and immutable per-load identity on queued messages. Reconcile quit with the same ordering and a bounded shutdown.

## Acceptance criteria

- [x] With an intentionally slow server, ordinary replacement preserves old Stop before new Start and uses matching session IDs.
- [x] Errors do not strand later messages. Quit cannot send a final report followed by stale progress.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (new `src/player/report.rs`; `src/player/playback.rs`, `src/player/mod.rs`, `src/app.rs`).

- One `Reporter` queue per signed-in session, owned by `Main` and passed to each Player. It replaces the per-load `spawn_reporter`. It sits above the Player so that close then reopen stays ordered, and quit can wait on a closed Player's reports.
- Each queued report carries its load's `play_session_id` and item. Requests are sent one at a time; a failed one is logged and the next is sent.
- Quit no longer sends directly (this replaces 25's `quit_report`). It finalizes the open load into the queue, queues a flush marker and waits for it under GPUI's 200 ms budget. It waits even with no Player open, which covers [26](26-release-encoders-cancelled-before-playback-starts.md)'s lost release after an immediate quit.
- Stale progress cannot follow the final Stopped: earlier progress is ahead of it in the queue, and a finalized load queues nothing.

Tradeoffs and uncertainty:

- Quit's Stopped now waits for the request in flight and anything queued. On a slow server it can miss the 200 ms budget where a direct send would have started at once.
- A progress backlog now delays the next load's Start too ([28](28-coalesce-obsolete-playback-progress.md)).
- A hung request holds the queue until the 30 s idle timeout (source inspection: reqwest's read timeout covers response headers). A timed-out request may still be processed late by the server.
- Quit relies on the background task running while the main thread blocks (source inspection of gpui-pre 0.3.9's macOS, Linux and Windows dispatchers; not run).
- Quit after sign-out does not wait for the old session's queue. Session expiry and logout still drop the Player without finalizing ([31](31-close-pip-when-authentication-expires.md)).

Gate 34 scenarios, recording server arrival order, `ItemId`, `MediaSourceId`, `PlaySessionId` and position:

1. Delay each report response by a few seconds, then Retry, change quality, go previous/next, Play now and Autoplay: old Stopped, `DELETE` (server-URL route) and watched (if completed) all arrive before the new Start, each with its own load's IDs.
2. Same delay, close and at once open another item: the same order across the two Players.
3. Fail a Progress, a Stopped and a watched request (HTTP 500 and dropped connection), and hang one: later messages are still sent, the hung one after about 30 s.
4. On macOS, Linux and Windows: Cmd-Q, Ctrl-Q or window close during playback, paused and in PiP gives one Stopped after anything already queued, then `DELETE`, and no later Progress.
5. With a short response delay (about 50 ms), quit immediately after a close, a replacement and a cancelled transcode load: the queued Stopped, `DELETE` and watched arrive.
6. Unresponsive server: the app exits within the budget. With nothing queued, quit is not visibly delayed.
