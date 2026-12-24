# 65: Navigate Home rows from the keyboard

**What to build:** Directional movement reveals cards across horizontally paged rows.

**Phase:** 6 — Keyboard, pointer and player interaction  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** ready-for-agent

**Blocked by:** [61: Make a poster usable without hover](61-make-a-poster-usable-without-hover.md), [64: Give Continue Watching and Next Up keyboard actions](64-give-continue-watching-and-next-up-keyboard-actions.md)

## Scope

Reuse existing row paging and focusable card behavior. Skip empty sections and keep stable identities as progressive rows arrive.

## Acceptance criteria

- [ ] Left and Right reveal the focused card beyond the viewport; vertical movement reaches populated adjacent rows.
- [ ] Users can exit the row normally; delayed content does not steal focus or change the activated item.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [73: Verify keyboard and pointer journeys](73-verify-keyboard-and-pointer-journeys.md). Do not run a build, test suite, lint or screenshot pass for this ticket.
