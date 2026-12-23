# 29: Protect resume position on premature termination

**What to build:** A clearly interrupted stream does not become watched or automatically advance.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Confirm how mpv surfaces partial responses first. Use available diagnostics, not an arbitrary percentage alone. If indistinguishable, document evidence and escalate rather than guessing.

## Acceptance criteria

- [ ] An evidenced early interruption preserves position, offers recovery and avoids watched and autoplay actions.
- [ ] Normal completion, unknown duration and explicit Play now behavior remain supported.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
