# 35: Give visible content one navigation decision

**What to build:** Rendering has a single explicit answer for the topmost visible destination.

**Phase:** 4 — Navigation and Search  
**Model:** L — Large reasoning model required  
**Type:** Implementation  
**Status:** done

**Blocked by:** [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md)

## Scope

Start with player, search, detail and tab precedence. Give off-tab details explicit identity at creation. Keep existing entities and subscriptions; no generic router or wholesale stack rewrite.

## Acceptance criteria

- [x] The same visible screen appears for login, each tab, details, Settings, Watch Stats, Search and Player as before this migration.
- [x] Callers can distinguish an underlying tab from an off-tab destination without inspecting runtime entity types.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/app.rs` only).

- `Main::visible(cx)` returns the one topmost destination, in this order: `Player`, `Search`, `OffTab` or `Detail` (the last page opened), `Tab`. `Player`, `Search` and `OffTab` belong to no tab.
- A page gets its `Placement` from its opener: Movie and Series are `UnderTab`; Settings and Watch stats are `OffTab`. Entities and subscriptions are unchanged.
- `AppView::render` draws content and the Library backdrop from that decision. Visible behavior is meant to be unchanged.

For later slices:

- 36: `src/app/title_bar.rs` still compares entity types and repeats the Search visibility test; replace both with `main.visible(cx)`.
- 37: `go_back` still pops `details` before it looks at Search.
- 38: `refresh_visible` still refreshes the page or tab under Search.
- `src/app.rs` is about 960 lines; the limit is 1,000.

Gate 45 scenarios: sign in; each tab with Backdrops on and off (shown on tab pages only); Movie, Series and Episode pages, nested Back; Settings and Watch stats, also opened over a detail page; Search by query and by empty focus with recent searches, over a tab and over a detail; Play and close from a tab, a detail page and Search.

### Gate 45 — 2026-12-23

PASS. Every destination exercised natively. [Evidence](../evidence/45-phase4-gate.md).
