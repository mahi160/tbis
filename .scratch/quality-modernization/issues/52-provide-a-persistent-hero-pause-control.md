# 52: Provide a persistent Hero pause control

**What to build:** Users can explicitly stop rotation and resume it without holding the pointer over artwork.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Use the shared button family. Keep manual pause distinct from temporary hover; persist for the current Home session only.

## Acceptance criteria

- [ ] Pause survives pointer exit, manual slide selection and refresh; Resume starts a full interval.
- [ ] No rotation control is offered for a single slide; manual navigation still works.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

A pause/resume button (icon-only, through `components/button.rs`) sits beside the dots. Not offered for one slide or with reduced motion. Behavior is for gate 59 to verify.
