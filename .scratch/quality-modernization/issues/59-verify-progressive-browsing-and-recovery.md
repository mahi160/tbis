# 59: Verify progressive browsing and recovery

**What to build:** Measure time to usable content and show that failures stay local.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** done — PASS (macOS)

**Blocked by:**
- [46: Show Continue Watching without waiting for Home](46-show-continue-watching-without-waiting-for-home.md)
- [47: Publish Next Up independently](47-publish-next-up-independently.md)
- [48: Keep the default Movies and Series rows independent](48-keep-the-default-movies-and-series-rows-independent.md)
- [49: Show successful Modern Library rows progressively](49-show-successful-modern-library-rows-progressively.md)
- [50: Retry a failed Home section in place](50-retry-a-failed-home-section-in-place.md)
- [51: Display the Hero before enrichment finishes](51-display-the-hero-before-enrichment-finishes.md)
- [52: Provide a persistent Hero pause control](52-provide-a-persistent-hero-pause-control.md)
- [53: Respect reduced motion and focus on the Hero](53-respect-reduced-motion-and-focus-on-the-hero.md)
- [54: Suspend the Hero when not visible](54-suspend-the-hero-when-not-visible.md)
- [55: Commit Library sorting with its results](55-commit-library-sorting-with-its-results.md)
- [56: Keep the selected Library after discovery errors](56-keep-the-selected-library-after-discovery-errors.md)
- [57: Reset the Episode list on a season change](57-reset-the-episode-list-on-a-season-change.md)
- [58: Retry failed Series or Episode loads](58-retry-failed-series-or-episode-loads.md)

## Scope

Use the baseline fixture. Delay each row in turn, invert response order, fail discovery, switch layouts, change sorting rapidly and select seasons after deep scrolling.

## Acceptance criteria

- [x] Record first actionable Continue Watching times, partial content, deduplication, retry scope, sort rollback, season positioning and stale-response handling.
- [x] Check Hero pause, reduced motion, inactive windows, one-slide and missing-art cases on a freshly compiled build. Include default and Modern layouts.
- [x] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

PASS on macOS with recorded gaps (2026-12-23). [Evidence](../evidence/59-phase5-gate.md).
