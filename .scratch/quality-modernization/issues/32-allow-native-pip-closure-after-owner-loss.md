# 32: Allow native PiP closure after owner loss

**What to build:** The native close control never traps a user in an ownerless PiP window.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md)

## Scope

Check weak owner availability before vetoing native closure. Preserve surface transfer when the owner exists.

## Acceptance criteria

- [x] Native close succeeds when the owner is gone. (temporary harness)
- [x] With a live owner the video returns to the main player once.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/player/pip.rs`).

- The native close handler returns `true` when the Player is gone, so the window closes. With a live Player it still vetoes and defers `leave_pip`, which takes `pip` once, so repeated requests move the video back once.

Uncertainty: Cmd/Ctrl+W and Escape in PiP go through `back`, not the native handler, and still do nothing without a Player. The title bar buttons are hidden on macOS, so which native close requests reach this window there is unverified. Since ticket 31, close and session expiry remove PiP, so no normal path should leave it ownerless.

Gate 34 scenarios:

1. Live Player: request native close (once, and repeatedly): video returns to the main window once, playback continues, PiP can be entered again.
2. Ownerless PiP (needs a temporary harness that drops the Player without `tear_down`): native close removes the window. Record how a native close can be requested on each PiP platform.
