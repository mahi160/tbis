# 33: Assess browsing while PiP continues

**What to build:** Provide a go or no-go recommendation for browsing behind PiP without changing playback behavior.

**Phase:** 3 — Playback correctness and lifecycle  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** done ([gate](../evidence/34-phase3-gate.md): pass with exceptions)

**Blocked by:** [31: Close PiP when authentication expires](31-close-pip-when-authentication-expires.md)

## Scope

Read the in-process PiP decision. Map who owns video, audio, focus and reports during navigation, logout and a second Play. Record findings in this ticket only.

## Acceptance criteria

- [x] Compare keeping the placeholder with a detached browsing experience and specify what a second Play would do.
- [x] Identify platform limits, risks and the smallest future experiment. No implementation or dependency changes.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [34: Verify playback transitions and PiP teardown](34-verify-playback-transitions-and-pip-teardown.md) owns execution and any measurements.

## Findings

2026-12-23, from reading the working tree. Nothing was built or run, so behavior described for detached browsing is inferred, and there are no measurements. No product code changed.

**Recommendation: no-go for this backlog. Keep the placeholder.** Browsing is not a view switch: the Player assumes it is the visible main-window content. Revisit as its own feature if the owner wants it, starting with the experiment below.

### Ownership during PiP

| Thing | Owner | With detached browsing |
| --- | --- | --- |
| mpv, audio | `PlayerView` in `Main.player` | Unchanged if the entity stays there, which also keeps quit and session expiry reaching it |
| Video surface | The Player's mpv, hosted in the PiP window | Main window must turn opaque, then transparent again **before** the video returns |
| Focus | Player's handle (main), `PipView`'s (PiP) | The Player takes focus back (below) |
| Sleep inhibitor, Now Playing | Player, synced from its `render` (Now Playing also on time updates) | `render` stops running |
| Reports | Player decides; the `Reporter` in `Main` sends | No change: timer and mpv events do not depend on drawing |

### Navigation, logout and second Play

| Event | Today | Needed when detached |
| --- | --- | --- |
| Navigation | Unavailable: `AppView::render` draws only the Player | A "Player shown" state separate from "Player exists"; `focus_search` is gated on the latter |
| Logout | Menu unreachable; session expiry calls `tear_down` | `log_out` drops `Main` without `tear_down`: orphan PiP window, no Stopped, volume and tracks lost. It must do what `session_expired` does |
| Second Play | Unreachable | `open_player` would overwrite the Player without `end_current` or `drop_pip`; `series_play` ignores a Series Play while a Player exists, so that button would do nothing |

### Second Play specification (the owner can change the window choice)

- Never two Players or two mpv instances.
- Same item: no reload; leave PiP and show the Player.
- Other item: the same Player finalizes the old load (Stopped or encoder release, not watched) and loads the new one, as Episode switching does (`play_next`), then leaves PiP so it plays where Play was pressed. A Player with no mpv is torn down and replaced.
- Series Play follows the same rule once Next Up resolves. PiP previous and next stay in PiP.
- Alternative: stay in PiP. Less window movement, but Play then changes a small window, maybe unseen.

### Other required work

- **Errors are invisible.** `PipView` shows none, including "stream ended early" (ticket 29) and a failed Autoplay load. A render failure also drops PiP, leaving a hidden Player with no video. These must bring the Player back or notify.
- **Focus theft.** `refocus` runs on media-key pause and seek, and on every Episode switch (PiP buttons, Autoplay, credit skip). It would take focus from search or lists. A pause change also arms the control hide timer, which hides the cursor (macOS: until it moves).
- **Stale system state.** Pausing from PiP would leave the sleep inhibitor held and Now Playing showing "playing". Both syncs must move out of `render`.
- **End of playback.** `close` leaves fullscreen and moves focus, though the user may be browsing.
- **Return.** `leave_pip` must tell `AppView` to show the Player. It does not activate the main window.
- **A way back** from the main window, if the PiP window is covered: new UI in `src/components/`.
- Watched state and progress on the browse screen go stale until the next navigation.

### Platform limits

- macOS: PiP is a floating panel (ADR-0006). The only platform where the experiment can be trusted now.
- Wayland: stacking is up to the compositor, so the panel may be hidden; the surface move is unverified there; activation on return may be refused; no media keys.
- X11 and XWayland: video does not attach at all. Windows: no PiP (`SUPPORTS_PIP` false).

### Gate observation (34, 2026-12-23)

With today's placeholder, pausing from PiP releases the sleep assertions while the main window is visible, but not while it is minimised ([risk 3](../evidence/34-phase3-gate.md#exceptions-and-open-risks)).

### Smallest future experiment

Throwaway branch, macOS: draw the browse screen while PiP is open (opaque window), redraw the Player when PiP closes (transparent), make `open_player` do nothing while a Player exists, and offer no logout. Record: VO and decoder frame drops while scrolling a library, against the placeholder; where focus goes when Autoplay or a media key fires while typing in search; sleep inhibitor and Now Playing after pausing in PiP; video position and size after return.

**Decision rule:** write a feature ticket with the work above only if the owner wants browsing, scrolling adds no frame drops and the video returns correctly every time. Otherwise keep the placeholder.

### For gate 34 (existing behavior, hypothesis)

The sleep inhibitor syncs only in `render`. If GPUI stops drawing a minimized or covered main window, pausing from PiP would not release it today. Check: minimize the main window, pause in PiP, inspect `pmset -g assertions`; resume and check again.
