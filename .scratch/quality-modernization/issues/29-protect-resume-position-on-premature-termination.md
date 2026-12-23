# 29: Protect resume position on premature termination

**What to build:** A clearly interrupted stream does not become watched or automatically advance.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Implementation  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [24: Unify ordinary playback termination](24-unify-ordinary-playback-termination.md)

## Scope

Confirm how mpv surfaces partial responses first. Use available diagnostics, not an arbitrary percentage alone. If indistinguishable, document evidence and escalate rather than guessing.

## Acceptance criteria

- [x] An evidenced early interruption preserves position, offers recovery and avoids watched and autoplay actions.
- [x] Normal completion, unknown duration and explicit Play now behavior remain supported. (unknown duration: inspection only)

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Evidence — 2026-12-23

mpv's `client.h` says `END_FILE` reason EOF can also mean an interrupted network connection. Confirmed with a throwaway probe: Homebrew mpv 0.42.0 CLI (not tbis, not Jellyfin), a local server cutting a generated 120 s clip (MKV, MP4, fMP4 HLS), both HTTP backends (`--curl-enabled=yes/no`), recording warn-or-worse log lines and the last `time-pos`.

| Case | End reason | Last position | `curl`/`ffmpeg` warning |
| --- | --- | --- | --- |
| Normal end | eof | 120 | none |
| Drop, server recovers; one HLS segment fails once | eof | 120 | yes |
| Drop, then 503 or connection refused | eof | 48 | yes |
| HLS segments fail from one point on | eof | 48 | yes |
| Stalled connection, FFmpeg backend | eof | 48 | yes |
| Stalled connection, libcurl backend | still open after 60 s | — | — |
| Server's own file truncated (MKV) | eof | 48 | none (only an `mkv` warning) |

Seeking past the end reports the full duration before EOF.

### Implementation — 2026-12-23

Not built, tested, linted or formatted; no tests added.

Changed (`src/mpv/events.rs`, `src/mpv/mod.rs`, `src/player/playback.rs`).

- A warn-or-worse log line with prefix `curl` or `ffmpeg` sends `FileEvent::ReadFailed` for the current load.
- An end of file counts as interrupted only when that was seen **and** the position is more than 10 s short of the duration.
- Then: no watched, no autoplay, position kept, and the existing "Playback stopped" panel ("The stream ended early…") with Retry, which resumes there, and Go back.
- Normal ends, unknown duration, Play now and Skip Credits keep their behavior.

Limits and uncertainty:

- Treated as complete, as before: an interruption in the last 10 s, unknown duration, and a truncated file on the server (indistinguishable from an overstated duration).
- The log prefixes are mpv internals. The Windows and Flatpak libmpv builds were not probed.
- The flag covers the whole load: a recovered hiccup plus a duration that overshoots by more than 10 s shows the panel at a genuine end.
- mpv delivers log messages after queued events, so a failure first logged at the instant of EOF could be missed. Probed failures logged retries first.
- A stalled libcurl connection stays buffering; nothing ends, so nothing changes here.
- As with other playback errors, Progress continues until Retry or close, and in PiP the panel is in the main window.
- Probe-only, unrelated to this change: a relative seek far past the end of the generated HLS clip never ended the file on either backend.

Gate 34 scenarios, on a server that can cut responses, recording reports, position and watched requests, on each platform's libmpv:

1. Direct play, connection drops mid-file and stays unavailable: panel after the buffer drains; no watched or autoplay; Retry resumes at that position; Go back reports Stopped there.
2. Server-URL route (HLS), segments fail from mid-file: the same.
3. One drop that recovers, then play to the end: watched and Autoplay as normal.
4. Normal end, unknown duration, Play now or Enter, Skip Credits and seek past the end, including after a recovered drop: unchanged.
5. Interrupted Episode in PiP with a next Episode: no advance; check the panel against the PiP notice; Retry works.
6. HLS relative seek past the end (see the probe note): record whether it ends with Jellyfin.
