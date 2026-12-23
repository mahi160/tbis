# 49: Show successful Modern Library rows progressively

**What to build:** One slow or failed Library cannot block other Libraries on Modern Home.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done

**Blocked by:** [46: Show Continue Watching without waiting for Home](46-show-continue-watching-without-waiting-for-home.md)

## Scope

Keep server order and identity stable as results arrive. Keep discovery failure distinct from an authoritative empty list. Reuse the existing row paging state.

## Acceptance criteria

- [ ] Out-of-order responses stay under their own headings and successful rows can be used immediately.
- [ ] A failed row does not erase another row; old layout responses cannot repopulate the new layout.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

Library discovery and each Library's row load separately, keyed by Library id in server order. A successful discovery replaces the set of rows; a failed one keeps them. Behavior is for gate 59 to verify.
