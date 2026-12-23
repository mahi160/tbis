# 10: Isolate playback preferences by account

**What to build:** Changing server or user cannot apply another account’s track, language, speed or quality choices.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Use server identity and stable user identity, never a token. Bind legacy preferences only to a known saved owner; document ambiguous legacy behavior.

## Acceptance criteria

- [x] Two users with matching item IDs do not share item or Series choices.
- [x] A known returning owner retains compatible preferences; device settings survive account changes.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

## Implementation handoff

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Changed:

- `src/config.rs`: track and playback memory (item track picks, speed, quality cap, subtitle delay, Series languages, the learned global language) is now stored in `account_track_prefs`, keyed by the session's server URL and then the Jellyfin user id. No token is part of the key. `Config::track_prefs` / `set_track_prefs` read and write only the signed-in account.
- `src/app.rs`, `src/player/mod.rs`: the Player, quit, close and session-expiry paths use those two methods.
- Settings values (preferred languages, bitrate cap, quality, upscaling, subtitle style, audio), volume and mute stay device-wide. Logout and `forget_session_at` leave every account's memory in place, and still clear recent searches (09).

Legacy `track_prefs` (one shared map with no owner), claimed when the config loads and written with the next save:

- Saved session present: all of it goes to that account. **Ambiguous:** older versions kept the map across logouts, so it can contain another account's picks, and they cannot be told apart.
- No saved session: the owner is unknown. It moves to `unowned_track_prefs`, is kept on disk and is never applied, including to the next account that signs in. A returning user in this state starts with empty memory.

Limits:

- Server identity is the saved URL string. The same server reached by another address (LAN and tailnet, or a different hostname case) gets separate memory. Jellyfin's server id is not stored in `Session`; using it would need a sign-in and saved-session change.
- An older build ignores `account_track_prefs` and drops it on its next save.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Add `config.rs` tests: two users on one server, and one user id on two servers, with matching item and Series ids, stay separate; memory survives `forget_session_at` and reload; legacy with a session is claimed by it; legacy without a session is preserved but not returned after a later login and reload.
2. User A picks tracks, speed, quality and subtitle delay; log out; user B plays the same item and another Episode of the Series: none of A's choices apply.
3. A signs back in: A's choices return. Settings values are unchanged throughout.
4. Repeat the switch through session expiry (HTTP 401) during playback: the last choices stay with the expired account.
5. Quit and window close during playback, then restart: choices are restored for that account.
