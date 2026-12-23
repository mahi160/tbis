# 15: Identify the correct Jellyfin client platform

**What to build:** The server sees the actual desktop platform instead of Mac on every device.

**Phase:** 2 — Privacy, credentials and data protection  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** blocked ([gate](../evidence/20-phase2-gate.md): hold; needs native Windows label evidence)

**Blocked by:** [07: Verify developer setup and capture the baseline](07-verify-developer-setup-and-capture-the-baseline.md)

## Scope

Update the canonical device label without changing device identity, authentication format or session ownership.

## Acceptance criteria

- [ ] macOS, Windows and Linux produce the intended labels on login and authenticated requests.
- [ ] The existing stable device ID is retained.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [20: Verify privacy and persistence boundaries](20-verify-privacy-and-persistence-boundaries.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

Blocker: 07 was not passed; the owner lifted its Phase 2 hold on 2026-12-22.

Traced: `auth_header` in `src/jellyfin/mod.rs` builds the header for sign-in, Quick Connect, every `Api` request and mpv's media requests. It hardcoded `Device="Mac"`.

Changed, in `src/jellyfin/mod.rs` only:

- `Device` is `Mac` on macOS, `Windows` on Windows and `Linux` on Linux, chosen at compile time.
- Client name, device ID, version, token and header format are unchanged.

Limits and open questions:

- `log::header_secrets` treats every quoted header value as a secret in mpv log lines. It already replaced `Mac`; on Windows and Linux it now replaces those words too. This only over-redacts, and is left as is.
- A server may keep showing `Mac` for an existing session until the client next authenticates a request; not checked.

Gate scenarios (nothing was compiled or run for this ticket, and no test was added):

1. Cargo batch on macOS, Windows and Linux.
2. On each platform, against a server: password sign-in, Quick Connect and a signed-in request send the matching `Device` label, and the server's dashboard shows it.
3. After upgrading a signed-in install, the device ID is unchanged and the session stays valid.
