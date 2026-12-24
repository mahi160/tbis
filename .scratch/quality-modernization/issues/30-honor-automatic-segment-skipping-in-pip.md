# 30: Honor automatic segment skipping in PiP

**What to build:** Automatic intro and credit skipping follows the same preference in both windows.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Separate segment detection from whether the main window draws a manual action. Preserve skip-once and autoplay decisions.

## Acceptance criteria

- [x] Automatic skipping works in PiP when enabled and does not repeat for one segment.
- [x] When disabled, no automatic seek occurs; PiP does not add a stray main-window overlay.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/playback.rs`).

- Detection (`current_segment`) is separate from the main window's offer (`active_segment`, none in PiP). Automatic skipping uses detection, so it works in PiP; the Skip button, `S` key and overlay state are unchanged.
- Skip-once, the credits-to-next-Episode decision and no skipping during a playback error are unchanged.
- A seek skip in PiP no longer raises the main window's controls.

Uncertainty: skipping credits into the next Episode in PiP goes through `play_next`, which still shows the main window's controls, as end-of-file Autoplay and the PiP next button already do.

Gate 34 scenarios, on an item with intro and credits segments:

1. Auto skip on, in PiP: the intro is skipped once; seeking back into it plays it; no button or controls appear in the main window.
2. Credits in PiP with a next Episode: it plays in PiP and the old one is marked watched. With Autoplay cancelled before entering PiP: it only seeks past the credits.
3. Movie credits in PiP: seeks past them and ends as a normal end of file.
4. Auto skip off: no seek in PiP, and `S` in the main window does nothing. Leaving PiP inside a segment shows the Skip button.
5. Main window, Auto skip on and off: as before.
