# 95: Describe repeatable UI verification scenes

**What to build:** A second tester can reproduce each important browsing and playback state without using the owner’s account.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** S — Luna / Haiku  
**Type:** Investigation only  
**Status:** ready-for-agent

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md), [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md), [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md), [94: Verify settings consistency and update recovery](94-verify-settings-consistency-and-update-recovery.md)

## Scope

Record the recipe and sanitized fixture requirements in this ticket. Prefer available development tools; no production debug modes, new dependencies or private media.

## Acceptance criteria

- [ ] List actions, starting data and expected visible state for empty, populated, loading, partial failure, retry, missing art, long text and a large season.
- [ ] Include buffering, fatal and recoverable player errors, PiP, theme, viewport and focus state. State which scenarios require hardware.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

Pending investigation.
