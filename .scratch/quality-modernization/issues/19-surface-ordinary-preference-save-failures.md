# 19: Surface ordinary preference save failures

**What to build:** A failed device preference save is visible instead of silently appearing durable.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Use the existing notification pattern at the shared application save boundary. Preserve dedicated logout errors and avoid repeated notifications.

## Acceptance criteria

- [x] A failed change explains that it may not survive restart and does not falsely report success.
- [x] Successful saves remain quiet; diagnostics contain no session information.

## Handoff

Ticket 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

`src/app.rs` now routes live Settings edits, Movies/Series sort, recent-search changes, and volume/track preferences on Player close through `AppView::save_preferences`. If a write fails, preferences still apply in memory and the existing error notification says they may not survive restart. The app shows one notice across consecutive failed preference saves. A successful preference save silently re-arms the notice. The shared save log includes only a fixed operation label and the I/O error kind, not raw errors or configuration/session data.

Login and final shutdown saves remain log-only. The dedicated logout warning and Ticket 18's separate `mpv.conf` recovery are unchanged. No save timing, config format or retry policy changed.

Gate scenarios for [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md):

1. In a disposable profile with fake session data, obstruct `config.json.tmp` (for example, put a directory at that path). Change a preference: it applies in memory, the prior config remains on disk, and the notification warns about restart. Trigger other preference saves during the failure and confirm they do not stack notices.
2. Remove the obstruction and change a preference. Confirm the save is quiet and the preferences survive reopening. Fail a subsequent write and check the notice can appear again. Exercise Settings, both sort subscriptions, recent searches and Player close.
3. Check the preference notification and its log lines for absence of fake tokens, server/user identifiers and search contents. With persistence blocked, logout must still show its dedicated warning; `mpv.conf` still uses its own warning and Retry.

Source inspection only. No build, tests, lint or screenshots ran; no tests were added.
