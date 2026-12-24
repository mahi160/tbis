# 41: Indicate pending server results alongside local matches

**What to build:** Local matches appear immediately without suggesting the search has finished.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Use restrained existing status UI. Keep the debounce, minimum length and empty-state rules.

## Acceptance criteria

- [x] A pending indicator remains discoverable with local results and no full-page spinner obscures them.
- [x] It clears on completion, cancellation and short queries without briefly showing No matches.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/search.rs`, `src/components/section.rs`).

- With local matches on screen and server requests pending, a muted "Searching…" sits at the right end of the first result heading. With no matches yet, the existing line above the page is unchanged.
- `section` takes an optional `note`; Search is its only caller. A heading row is used so results do not move up when the note clears.
- `loading`, the debounce, minimum length and "No matches" rule are unchanged.

Uncertainty: the note scrolls with its heading. Server results can still add a section above the noted one (e.g. Movies above a locally matched Series), as before.

Gate 45 scenarios, with a slow server: a query with local matches shows the note until all three categories return, then nothing moves; a query with none shows the line, never "No matches" first; shorten to one character or clear while pending: no note; change the query while pending; fail a request: the error shows and the note clears.

### Gate 45 — 2026-12-23

PASS. Observed natively. [Evidence](../evidence/45-phase4-gate.md).
