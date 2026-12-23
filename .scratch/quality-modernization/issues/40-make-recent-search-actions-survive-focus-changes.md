# 40: Make recent search actions survive focus changes

**What to build:** Recent searches can be picked or cleared reliably without racing input blur.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Confirm mouse and keyboard event order; keep the search interaction alive while focus is inside its controls. Do not add arbitrary delays.

## Acceptance criteria

- [x] A single Clear action removes history and stays cleared after reopening; selecting a row starts that search.
- [x] Leaving Search still dismisses the empty recent list and does not flicker or double-activate.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Event order, read from the installed gpui sources: gpui-kit `Button` calls `prevent_default` on mouse down, so a mouse press on Clear never blurred the field. Rows activated on press. By keyboard neither was reachable: Tab from the field stops on the account button, which hid the list, and rows were not focusable.

Changed (`src/app.rs`, new `src/app/search_focus.rs`, `src/app/title_bar.rs`, `src/search.rs`, `src/components/episode.rs`).

- `SearchView::recent_focus` contains the list. The field's Blur and the list's focus-out close Search only when focus has left both.
- Tab from the field, while recent searches show, moves to Clear, then the rows.
- Rows are tab stops with a focus-visible background; they activate on click, Enter or Space. A press keeps focus in the field.
- Clear returns focus to the field.
- A tab switch (`cmd-1`–`3` reach it from the list) closes Search and focuses the app.
- The search handlers moved to `src/app/search_focus.rs`; `src/app.rs` is 938 lines.

Uncertainty: Shift-Tab from Clear and Tab past the last row go to the title bar and close the list; neither returns to the field. Poster and Episode results are not covered (67).

Gate 45 scenarios: with history, open Search by icon and by `cmd-F`. Mouse: Clear once (list gone, field still focused, stays empty after reopening and relaunch); click a row (that search runs, once); press a row and drag off (nothing happens, list stays). Keyboard: Tab to Clear and to a row, Enter and Space on each, held Enter. Leave by clicking the page, a title-bar tab, the account menu, and `cmd-2` / `cmd-[` from a focused row: the list closes without flicker. Switch to another app and back with focus in the field and on a row.

### Gate 45 — 2026-12-23

PASS. Gate fixes: app shortcuts survive an unmounted focused control; the closed list repaints after focus leaves (no automated regressions). [Evidence](../evidence/45-phase4-gate.md).
