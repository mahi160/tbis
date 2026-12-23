# 51: Display the Hero before enrichment finishes

**What to build:** Featured titles remain usable while optional artwork and details arrive.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [46: Show Continue Watching without waiting for Home](46-show-continue-watching-without-waiting-for-home.md)

## Scope

Separate choosing slides from enriching them. Match updates by item and current refresh. Do not delay playback rows or issue enrichment for the default layout.

## Acceptance criteria

- [ ] A stalled detail request cannot block the initial featured title, Play or More info.
- [ ] Failed enrichment preserves fallback metadata and late responses never replace a different active slide.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
