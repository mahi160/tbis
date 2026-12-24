# 12: Reject redirects on password submission

**What to build:** The app never replays a password POST at a redirected destination.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done ([gate](../evidence/20-phase2-gate.md): pass)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Use the installed HTTP client’s per-request redirect policy. Do not change ordinary media or release downloads.

## Acceptance criteria

- [x] A 307 or 308 does not send credentials to a second origin; explain how to enter the final server address.
- [x] Successful login and incorrect-password feedback remain distinct.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: `login` POSTed the password with the client's default redirect policy, which follows 307/308 and replays the body. `TimedHttpClient::send` passes the request unchanged to `ReqwestClient`, which reads the `RedirectPolicy` extension and applies it to that request (read in installed `gpui-pre-reqwest-client` 0.3.9 and `gpui-pre-reqwest` 0.12.15).

Changed, in `src/jellyfin/auth.rs` only:

- The `AuthenticateByName` POST sets `RedirectPolicy::NoFollow`.
- Any 3xx response (not only 307/308) returns: "The server redirected sign-in, so your password was not sent on. Open {server} in a browser, then enter the address it ends up at, up to /web." The 401 message is unchanged.

Limits and open questions:

- The preceding `GET /System/Info/Public` carries no credentials and still follows redirects. So an `http` address that the server upgrades to `https` passes that check, then is rejected at the POST. The password has by then gone to the entered address once.
- The redirect target (`Location`) is deliberately not shown, so a server's redirect does not suggest where to type a password.
- Quick Connect (Ticket 13), media and release downloads are unchanged.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch. Through `TimedHttpClient` (or `login` with the real client), against controlled servers: a 307 and a 308 on `AuthenticateByName` to a second origin return the redirect message, and the second origin receives no request. Repeat for 302.
2. Successful and passwordless sign-in still work; a wrong password still shows "Incorrect username or password."
3. The redirect message is readable on the sign-in screen at 800 × 560, and signing in with the final address succeeds.
