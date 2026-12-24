# 43: Retry only a failed search category

**What to build:** A user can recover missing results without retyping or disturbing successful sections.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [42: Keep successful search categories on partial failure](42-keep-successful-search-categories-on-partial-failure.md)

## Scope

Reuse the existing category request and query cancellation rules. Keep retry actions local to failed sections.

## Acceptance criteria

- [x] Retry refreshes only the failed category, preserves visible successes and cannot run twice concurrently.
- [x] Changing the query while retrying cannot reinsert the old category.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/search.rs` only).

- A failed category's section shows `error_banner`: its error and a Retry button. Retry asks only that category, through the same `request` the query uses.
- While retrying (`Fetch::Retrying`) the section, its error and its items stay, the button spins, and a second retry is ignored. The global "Searching…" does not return.
- The retry task lives in its `Category`, so a new query drops it with the old category; requests still pending in `_search` are untouched.
- Each section body has its own element id, so the three Retry buttons stay distinct.

Uncertainty: Retry pressed by keyboard leaves no focus once a successful answer removes the button, so app shortcuts may need a click first (not checked; see 67). A retry that succeeds with no items removes the section.

Gate 45 scenarios: fail each category alone and all three; Retry one and confirm a single request for that type while the others stay still; click twice quickly; let a retry fail again; change the query while a retry is delayed: nothing from it appears; retry one category while another is still pending.

### Gate 45 — 2026-12-23

PASS. Correction: a pending Retry dims but does not spin. Retry keeps or releases focus safely. [Evidence](../evidence/45-phase4-gate.md).
