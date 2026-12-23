# 44: Refresh matching search items in place

**What to build:** Fresh server metadata replaces stale local progress without moving cards.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Match by stable ID, keep initial order and append unseen IDs once. Preserve local-only items.

## Acceptance criteria

- [x] A matching result gets the new watched state and playback position without changing its index.
- [x] Duplicate server IDs do not create additional cards.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`merge` in `src/search.rs` only).

- A server item replaces the shown item with the same ID at the same index; unseen IDs append once; local-only items stay. Retry goes through the same path.
- Local Library items and search results come from the same query fields, so replacing loses nothing.
- `merge_keeps_shown_order_and_skips_duplicates` checks IDs only; it does not cover replacement.

Not covered: results are not requested again after Play or Back (`refresh_visible` skips Search), so progress made from a result shows only after the query changes. The ticket does not ask for it.

Gate 45: add a regression for replacement at the same index and for duplicate server IDs. Scenario: watch part of an item elsewhere, leave the Library loaded, search: the card updates in place; a card matched only locally stays.

### Gate 45 — 2026-12-23

PASS. Regressions added. Duplicate IDs checked by unit test only. No reload after Play: recommended to keep. [Evidence](../evidence/45-phase4-gate.md).
