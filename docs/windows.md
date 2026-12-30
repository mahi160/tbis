# Windows validation status

The owner reports that Windows playback is working. The tested app version, GPU, driver and codecs have not been recorded, so this confirms a working playback report, not the acceptance matrix below. Detailed UI, login, network playback, GPU interoperability, SMTC/power/cursor checks and screenshots remain **unverified**. The Windows video architecture remains [proposed in ADR-0007: Render Windows video beneath gpui with D3D11 and DirectComposition](adr/0007-windows-video-surface.md) until those results are recorded; the CI self-test is GPU-free.

Build steps, toolchain and CI status are in [Windows builds and releases](windows-build.md). Application release cross-building from macOS remains blocked by gpui's Windows-host-only HLSL generation (`shaders_bytes.rs` is not produced there).

## Logs

tbis has no console on Windows; it writes its log to `%APPDATA%\tbis\tbis.log` (`%APPDATA%\tbis-dev\` for an unbundled `cargo run`), so a read-only install folder still gets one. Each launch moves the previous run's log to `tbis.previous.log` beside it, so the log of a crashed or failed run survives one relaunch. Attach both to a bug report. Only one instance runs per data folder: a second launch waits up to 5 seconds for the first to exit, then quits without a window and leaves both logs alone.

## Portability audit

- Shader `glsl-shaders` lists are joined with `std::env::join_paths`, so they use `;` on Windows and `:` elsewhere. The output-seam test uses literal complete path-list expectations, including Windows drive-letter paths. The test passed in the macOS release suite; shader application on Windows is unverified.
- `support_dir::app_support_dir()` uses `dirs::data_dir().join("tbis")`; shader, font and mpv support paths are joined as filesystem paths, not split on drive-letter colons. No support-directory change was needed.
- Screenshots use `dirs::picture_dir().join("tbis")` when Pictures is available and pass the resulting filename as one `screenshot-to-file` command argument. This is not an mpv path list. The existing Pictures location is unchanged; actual Windows file creation is unverified.
- PiP code compiles on every OS; the per-OS `SUPPORTS_PIP` constant beside each video surface is `false` on Windows, so there is no PiP button, `P` binding or help row there. macOS/Linux retain their existing PiP implementation; regression acceptance remains unverified.
- Only macOS receives the traffic-light position and extra brand lead (`design::window::TRAFFIC_LIGHTS` is `None` elsewhere). gpui-kit's installed TitleBar supplies Windows caption controls through `WindowControlArea` and a drag region; these are retained rather than replaced. Its Kbd formats Control as `Ctrl` outside macOS, and the app binds platform shortcuts with `secondary`. The repository search found no hardcoded Command glyph in UI text, only a comment. Actual rendered hints remain unverified.

## Manual acceptance matrix

Record Windows version, GPU model/driver, display scale, media codec/resolution, active decoder, observed frame drops, logs and screenshots with each result. A successful build or `--self-test` is not GPU evidence.

| Acceptance | Intel | AMD | NVIDIA |
| --- | --- | --- | --- |
| Ticket 01 launch and Windows smoke test | Unrun | Unrun | Unrun |
| mpv D3D11 render context, `gpu-next` renderer (mpv log) | Unverified | Unverified | Unverified |
| Video beneath transparent controls, no black/occluded video | Unverified | Unverified | Unverified |
| `d3d11va`, `d3d11va-copy`, software fallback and dropped frames | Unverified | Unverified | Unverified |
| Resize, minimize/restore, fullscreen, repeated open/close | Unverified | Unverified | Unverified |
| Device/render failure shown; close/reopen recovers | Unverified | Unverified | Unverified |
| Anime4K fast/quality apply; Off clears shaders | Unverified | Unverified | Unverified |
| Screenshot saved under Windows Pictures/tbis | Unverified | Unverified | Unverified |
| PiP absent from controls/help; P does not invoke PiP | Unverified | Unverified | Unverified |
| Cursor restored after leaving playback | Unverified | Unverified | Unverified |
| Brand, centered content, caption buttons, border at 100%/150% | Unverified | Unverified | Unverified |
| Drag, double-click maximize, caption actions and Aero snap | Unverified | Unverified | Unverified |
| Ctrl hints; no Command glyph in rendered UI | Unverified | Unverified | Unverified |

Screenshot acceptance is explicitly **unverified**. Before using screenshots as evidence, confirm the binary was freshly recompiled (`Compiling tbis`, not merely `Finished`) as required by the repository UI instructions. macOS/Linux PiP and existing title-bar appearance also need manual regression acceptance.
