# 53: Respect reduced motion and focus on the Hero

**What to build:** The featured title stays still while keyboard users interact or reduced motion is enabled.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [52: Provide a persistent Hero pause control](52-provide-a-persistent-hero-pause-control.md)

## Scope

Apply pause policy to the advance timer as well as the visual animation. Do not erase manual pause on focus changes.

## Acceptance criteria

- [ ] Reduced motion stops automatic rotation, including after a refresh, and leaves manual selection available.
- [ ] Focus within the Hero pauses rotation; leaving resumes only if otherwise permitted.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

`sync_rotation` is the one place that decides whether the timer runs: reduced motion, manual pause, hover, focus on the slides, window inactive and Home hidden all stop it. Focus on the pause button itself does not, so Resume works from the keyboard. The dots and side slides are not keyboard-focusable (as before). Behavior is for gate 59 to verify.
