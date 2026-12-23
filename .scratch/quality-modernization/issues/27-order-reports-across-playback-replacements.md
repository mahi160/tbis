# 27: Order reports across playback replacements

**What to build:** A delayed Stop from an old load cannot arrive after the next Start due to separate local queues.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [25: Use the same finalization decisions on quit](25-use-the-same-finalization-decisions-on-quit.md)

## Scope

Keep one ordering authority per player and immutable per-load identity on queued messages. Reconcile quit with the same ordering and a bounded shutdown.

## Acceptance criteria

- [ ] With an intentionally slow server, ordinary replacement preserves old Stop before new Start and uses matching session IDs.
- [ ] Errors do not strand later messages. Quit cannot send a final report followed by stale progress.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
