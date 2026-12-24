# 13: Reject redirects throughout Quick Connect

**What to build:** Quick Connect cannot replay secrets through a redirect during initiation, polling or login.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Apply the authentication redirect policy at each Quick Connect request; keep cancellation working.

## Acceptance criteria

- [x] Redirects terminate the attempt with actionable feedback and no secret in messages.
- [x] Ordinary pending, approved and cancelled flows still work.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: the three Quick Connect requests used the client's default redirect policy. `AuthenticateWithQuickConnect` carries the secret in its body and `Connect` in its query. The only caller, `quick_connect_start` in `src/login.rs`, already ends the attempt and shows the message on any `Err`.

Changed, in `src/jellyfin/auth.rs` only:

- `quick_connect_initiate`, `quick_connect_poll` and `quick_connect_login` set `RedirectPolicy::NoFollow`, using the pass-through Ticket 12 confirmed.
- Any 3xx response returns: "The server redirected Quick Connect, so sign-in was stopped. Open {server} in a browser, then enter the address it ends up at, up to /web." It names only the server address, not the secret or `Location`.
- Polling, cancellation and the other error messages are unchanged.

Limits and open questions:

- An `http` address that the server upgrades to `https` is now rejected at initiation, before a code or secret exists.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. With the real client against controlled servers, redirect each of the three requests in turn (302, 307 and 308) to a second origin: each returns the redirect message without the secret, and the second origin receives no request.
2. Through the sign-in screen: a redirect at initiation shows the message with no code; at polling or login it removes the code and shows the message. No further polls follow, and Quick Connect can be started again.
3. Pending then approved signs in. An expired code and a server with Quick Connect off keep their messages.
4. Cancel while a code is shown: polling stops, no error appears, and a new attempt works.
5. The message is readable on the sign-in screen at 800 × 560.
