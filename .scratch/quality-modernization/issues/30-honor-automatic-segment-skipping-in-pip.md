# 30: Honor automatic segment skipping in PiP

**What to build:** Automatic intro and credit skipping follows the same preference in both windows.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Separate segment detection from whether the main window draws a manual action. Preserve skip-once and autoplay decisions.

## Acceptance criteria

- [ ] Automatic skipping works in PiP when enabled and does not repeat for one segment.
- [ ] When disabled, no automatic seek occurs; PiP does not add a stray main-window overlay.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
