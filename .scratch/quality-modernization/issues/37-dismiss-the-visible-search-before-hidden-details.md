# 37: Dismiss the visible search before hidden details

**What to build:** Back removes only the topmost visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)

## Scope

Use the shared content precedence and preserve text-input editing shortcuts. Cancel obsolete navigation lookups when dismissing their origin.

## Acceptance criteria

- [x] Back from Search over a detail exposes the same underlying detail, not the tab behind it.
- [x] A second Back returns to the prior destination. Tab root Back is harmless.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`go_back` in `src/app.rs` only).

- Back follows `main.visible(cx)`: Search is dismissed first and the page under it stays; otherwise the last detail page is popped. At a tab it only closes an empty search field.
- Dismissing Search now cancels a pending series Play lookup and moves focus to the app, so a following `cmd-[` still arrives.
- Key bindings are unchanged: `GoBack` stays `!Input`. The mouse Back button works whatever has focus.

Uncertainty: editing or clearing the query in the field (including Escape) does not cancel a pending lookup.

Gate 45 scenarios: open a Movie or Series page, search over it (by query and by empty focus with recent searches), then Back twice by `cmd-[` and by mouse button: the same page, then the tab. Repeat over Settings and over nested pages. Back at a tab root does nothing and does not cancel a pending Play. Play a Series from a result and press Back before the lookup returns (slow server): no Player opens. In the search field, `cmd-[` edits text and does not navigate.

### Gate 45 — 2026-12-23

PASS. Gate fix: a query change now cancels a pending Play lookup (no automated regression). [Evidence](../evidence/45-phase4-gate.md).
