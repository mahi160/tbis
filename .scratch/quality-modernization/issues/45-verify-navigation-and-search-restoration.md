# 45: Verify navigation and search restoration

**What to build:** Demonstrate that focus, visible content, Back and selection agree across navigation.

**Phase:** 4 — Navigation and Search  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** done — PASS (macOS)

**Blocked by:**
- [35: Give visible content one navigation decision](35-give-visible-content-one-navigation-decision.md)
- [36: Align the title bar with visible content](36-align-the-title-bar-with-visible-content.md)
- [37: Dismiss the visible search before hidden details](37-dismiss-the-visible-search-before-hidden-details.md)
- [38: Return from a search result to the same query](38-return-from-a-search-result-to-the-same-query.md)
- [39: Restore the search scroll anchor](39-restore-the-search-scroll-anchor.md)
- [40: Make recent search actions survive focus changes](40-make-recent-search-actions-survive-focus-changes.md)
- [41: Indicate pending server results alongside local matches](41-indicate-pending-server-results-alongside-local-matches.md)
- [42: Keep successful search categories on partial failure](42-keep-successful-search-categories-on-partial-failure.md)
- [43: Retry only a failed search category](43-retry-only-a-failed-search-category.md)
- [44: Refresh matching search items in place](44-refresh-matching-search-items-in-place.md)

## Scope

Exercise nested details, direct Play, settings, tabs, recent history and a long query. Delay and fail each search category independently.

## Acceptance criteria

- [x] Record restoration of query, scroll, tab selection and prior detail after Back, including stale lookup cancellation.
- [x] Cover local pending feedback, partial success, Retry, a changed query during Retry and fresh metadata without duplicate results.
- [x] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

**PASS for macOS** (2026-12-23). 117 tests, strict Clippy, fmt and release build pass; three defects found and fixed. Windows, Linux/Flatpak and a real server are not covered. [Evidence, per-ticket decisions and recommendations](../evidence/45-phase4-gate.md).
