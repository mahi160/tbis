# 48: Keep the default Movies and Series rows independent

**What to build:** Users of the non-Hero layout retain successful rows when another request fails.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [46: Show Continue Watching without waiting for Home](46-show-continue-watching-without-waiting-for-home.md)

## Scope

Reuse section state for Movies and Series. Preserve unstarted filtering, ordering and deduplication against Continue Watching.

## Acceptance criteria

- [ ] A failed Series request leaves Movies usable and vice versa.
- [ ] The default layout still avoids Modern-only requests and does not repeat resumed Movies.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

Movies and Series are separate sections; Libraries are only requested in the Modern layout. Behavior is for gate 59 to verify.
