# 73: Verify keyboard and pointer journeys

**What to build:** Demonstrate usable focus and equivalent actions throughout the application.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** V — Phase verifier, with native tester where required  
**Type:** Verification gate  
**Status:** hold (owner exception, not run live)

**Blocked by:**
- [60: Make the Settings sidebar keyboard accessible](60-make-the-settings-sidebar-keyboard-accessible.md)
- [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md)
- [62: Move through the Library grid with arrows](62-move-through-the-library-grid-with-arrows.md)
- [63: Restore Library focus after resize or Back](63-restore-library-focus-after-resize-or-back.md)
- [64: Give Continue Watching and Next Up keyboard actions](64-give-continue-watching-and-next-up-keyboard-actions.md)
- [65: Navigate Home rows from the keyboard](65-navigate-home-rows-from-the-keyboard.md)
- [66: Activate Episode rows without a pointer](66-activate-episode-rows-without-a-pointer.md)
- [67: Restore keyboard focus to a Search result](67-restore-keyboard-focus-to-a-search-result.md)
- [68: Enlarge Hero target areas and enable keyboard selection](68-enlarge-hero-target-areas-and-enable-keyboard-selection.md)
- [69: Reveal full card titles on hover and focus](69-reveal-full-card-titles-on-hover-and-focus.md)
- [70: Keep player shortcuts out of focused controls](70-keep-player-shortcuts-out-of-focused-controls.md)
- [71: Keep PiP seeking independent of main-window geometry](71-keep-pip-seeking-independent-of-main-window-geometry.md)
- [72: Offer a clickable return from PiP](72-offer-a-clickable-return-from-pip.md)

## Scope

Use keyboard-only and pointer passes on a fresh native build. Include Login, both Home layouts, Library, Search, details, Settings, Player and PiP. Reuse the same captures across gates where applicable.

## Acceptance criteria

- [ ] Record Tab escape, arrow movement, focus restoration, menu activation, PiP return and slider fractions after resize. Document platform-specific gaps.
- [ ] Inspect every bundled theme at minimum and typical window sizes with long titles, loading, missing artwork, error, hover and focus states. Record actual defects separately from unobserved risks.
- [ ] Record a pass or hold decision against every phase ticket, including unavailable native checks and the owner of each open risk.

## Verification protocol

Review the combined phase diff and the acceptance lists of all phase tickets. Add or complete the smallest behavior regressions that cover the changed risks, then run one integrated check batch per the [phase protocol](../PLAN.md#phase-protocol). Fix or return failures to their owner and rerun only the affected checks. Record commands, host, revision, results and unverified cases here. Do not mark the gate passed on missing required evidence.

## Evidence and decision

HOLD. See [the gate record](../evidence/73-phase6-gate.md).
