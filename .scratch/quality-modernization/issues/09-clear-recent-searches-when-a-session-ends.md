# 09: Clear recent searches when a session ends

**What to build:** After logout or expiry another user sees no previous searches.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Use the shared session-forgetting path, including the in-memory state. Preserve the existing durable-logout warning.

## Acceptance criteria

- [x] A new login and a restart both show no previous searches.
- [x] Theme, device identity and window preferences remain unchanged.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation handoff

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Changed: `forget_session_at` in `src/config.rs` now clears `recent_searches` in memory and in the same save that removes the session. Logout and session expiry both reach it through `AppView::log_out`, which also replaces the main screen, dropping the `SearchView` copy of the list. The durable-logout warning is unchanged, and no other saved field is touched.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Extend the logout tests in `config.rs`: searches are empty in memory and after reload; theme, `device_id` and window are unchanged.
2. Search, log out, sign in as another user: focusing Search shows no recents. Restart: still none.
3. Same after session expiry (HTTP 401).
4. Failed logout save: the warning appears and a new login in the same run shows no recents. A restart may restore the old session together with its searches, as the warning says.

Open question: searches left on disk by a logout made **before** this change are not purged; the next sign-in on such an install still shows them until Clear or another logout. Covering that upgrade case would need a second clearing point at load or login, outside the shared path this ticket names.
