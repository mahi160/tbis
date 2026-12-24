# 42: Keep successful search categories on partial failure

**What to build:** A failed Episode request cannot hide successful Movies or Series.

**Phase:** 4 — Navigation and Search  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Accept each category independently, preserve local matches and keep cancellation tied to the active query.

## Acceptance criteria

- [x] One failure leaves successful and local results usable with an explanation for the affected category.
- [x] All failures remain distinct from no matches; stale responses cannot populate a newer query.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/search.rs` only).

- `results`, `loading` and `error` are replaced by `categories: [Category; 3]` in `KINDS` order, each with its items and `Fetch::{Done, Pending, Failed}`.
- Each category is applied as soon as its request answers, so a slow or hanging one no longer holds back the others. All three stay in `_search`, so a newer query still drops them together.
- A failed category keeps its local matches and shows `Search failed: …` under its heading; with no items it shows heading and error alone. No matches appears only when nothing is pending, failed or found.

For 43: retry the categories that are `Fetch::Failed`. The retry must be dropped by `set_query`; storing it in `_search` would cancel any request still pending.

Uncertainty: a late category can be inserted above one already on screen and move it (e.g. Movies answering after Series with no local matches). A server that is down shows the same error three times.

Gate 45 scenarios, delaying and failing each category alone: the others appear and open; local matches stay under the error; all three failing shows three errors and never No matches; one failing with the rest empty shows only its error; change the query while one is delayed: it never lands.

### Gate 45 — 2026-12-23

PASS. A late section does push later ones down. Recommended: keep. [Evidence](../evidence/45-phase4-gate.md).
