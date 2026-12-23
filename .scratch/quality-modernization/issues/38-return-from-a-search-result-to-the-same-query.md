# 38: Return from a search result to the same query

**What to build:** Opening a result and going Back restores the search instead of erasing it.

**Phase:** 4 — Navigation and Search  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [37: Dismiss the visible search before hidden details](37-dismiss-the-visible-search-before-hidden-details.md)

## Scope

Keep the result origin when pushing a detail. Distinguish a suspended search from a visible one. Preserve explicit tab-switch dismissal.

## Acceptance criteria

- [x] Movie and Series results open above Search and return to the same query and results, including nested details.
- [x] Direct Play and close return to the search; an explicit tab switch does not revive it unexpectedly.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/app.rs`, `src/app/title_bar.rs`).

- `Main.search_depth` counts the pages under Search. A Movie or Series page pushed above it suspends the search: the field collapses, and the query and `SearchView` results stay. `visible` returns `Search` again once Back pops to that depth.
- `set_detail` now clears only a visible search, and only for Settings and Watch stats. A tab switch and dismissing Search still clear it.
- Focusing search (`cmd-F` or the icon) over a page lifts a suspended search to the top with its old query. Back then dismisses it, and Back through the pages underneath no longer returns to it. This was a choice; change it if the gate finds it surprising.
- Direct Play from a result already kept the query; no change there.

Not covered: scroll position (39); watched state and progress in the results are not reloaded after Play or Back (44); keyboard focus on the opened result (67).

`src/app.rs` is 977 lines, so no module split.

Gate 45 scenarios: search, open a Movie, Series and Episode result, then Back by button, `cmd-[` and mouse: same query and results, no tab selected, field shown again. Nested: result, then a page from it, then Back twice. Search over a detail page, open a result, Back three times: result, search, detail, tab. Play a Movie and a Series from a result and close; close a Player opened from a page above Search. Settings or Watch stats from a page above Search returns through it; from a visible Search it clears the query. A tab switch from a page above Search, then `cmd-F`: empty field. `cmd-F` on a page above Search shows the old results.

### Gate 45 — 2026-12-23

PASS. Open choice: after `cmd-F` on a result's page, Back no longer returns to the results. Recommended: change it. [Evidence](../evidence/45-phase4-gate.md).

### Follow-up — `cmd-F` on a result's page

Changed as recommended (`src/app.rs`, `src/app/search_focus.rs`): dismissing a raised Search returns to the page and keeps the results for a later Back. Editing or clearing the query while it is raised dismisses it as before. Unit tests, strict Clippy and the format check pass on macOS; not yet checked in the running app.
