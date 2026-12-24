# 39: Restore the search scroll anchor

**What to build:** Returning from a result reveals the same area of a long result set.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [38: Return from a search result to the same query](38-return-from-a-search-result-to-the-same-query.md)

## Scope

Keep a scroll anchor for the active query. Avoid retaining old positions after a new query or account change.

## Acceptance criteria

- [x] Opening a late result and returning keeps that result visible without scrolling from the top.
- [x] A new query starts at the beginning and a shorter list clamps safely.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/search.rs` only).

- `SearchView` owns a `ScrollHandle` for its page, so the position survives while a page or Player covers Search.
- `set_query` resets it for every changed query, including clearing and picking a recent search. A new account gets a new `SearchView`.
- The anchor is a pixel offset, clamped by gpui to the content height. A window resize that changes the poster column count while a result is open can move the opened result out of view.
- Server results that arrive late append within each section, so a later section can shift down by the added rows.

Gate 45 scenarios: in a result set taller than the window, open a late Episode and a late Movie, return: the same area shows. Do the same with direct Play, and with `cmd-F` from a page above Search. Type a different query after scrolling: it starts at the top. Return after narrowing the window.

### Gate 45 — 2026-12-23

PASS. Known limit confirmed: after a resize the opened row can be out of view. [Evidence](../evidence/45-phase4-gate.md).
