# 36: Align the title bar with visible content

**What to build:** Selected tabs consistently reflect the visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Use the shared decision instead of classifying entity types or duplicating search visibility. Keep Movie and Series details associated with their originating tab.

## Acceptance criteria

- [x] Search, Settings and Watch Stats do not highlight an unrelated tab.
- [x] Returning from those screens restores the correct selection.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/app/title_bar.rs` only).

- A tab is selected only when `main.visible(cx)` is `Detail` or `Tab`. This replaces the entity-type comparison and the second copy of the Search visibility test. Visible behavior is meant to be unchanged.
- `main.tab` does not change when Search, Settings or Watch stats open, so dismissing them selects the same tab again. Settings and Watch stats only emit `Nav::Back`, so no Movie or Series page can open above them.

Gate 45 scenarios: from each tab, open Search (by query and by empty focus with recent searches), Settings and Watch stats: no tab is selected; dismiss each and the same tab is selected. Movie and Series pages, including nested ones, keep their tab selected, also after Search over them is dismissed.

### Gate 45 — 2026-12-23

PASS. Observed natively. [Evidence](../evidence/45-phase4-gate.md).
