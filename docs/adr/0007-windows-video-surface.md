---
status: proposed
---

# Render Windows video beneath gpui with D3D11 and DirectComposition

This supersedes the Windows paragraph of [ADR-0001](0001-mpv-native-layer-under-gpui.md). Status is **PROPOSED**, not accepted: the implementation exists, but ticket 05 GPU evidence is unavailable and ticket 01 Windows smoke testing remains unrun. Reading the source is not proof that the composition or driver interop works on hardware.

## Proposed architecture and current implementation

`src/platform/windows/video.rs` creates its own hardware D3D11 device, DXGI composition swap chain, DirectComposition device, visual and HWND target. `CreateTargetForHwnd(hwnd, false)` requests a bottom target beneath gpui's topmost target. A window holds only one target of each kind, so gpui must take the topmost one: gpui takes the bottom one (still so in 0.3.0), which broke every playback from tbis 0.11.0, and `vendor/gpui_renderer_d3d11` patches that one line. The self-test (`--self-test`, run by the Windows bundle script) renders one frame through mpv's D3D11 API on a WARP device, then opens a gpui window and checks that the video's target is free; a gpui upgrade must keep it passing and drop or redo the patch. The Player makes the gpui window transparent and draws controls above the video. The intended result is one visible window, without a child video HWND covering the controls.

mpv renders through its Direct3D 11 render API (mpv 0.42) straight into the swap chain's backbuffer, on the same device that owns the swap chain, followed by `Present(1, ...)`. There is no intermediate texture or copy. The renderer is left to mpv, which from 0.43 development builds picks `gpu-next` and falls back to `gpu`. The swap chain is BGRA8 with two buffers, flip-sequential presentation and ignored alpha, so output is SDR: HDR video is tone-mapped by mpv.

The configured decoder preference is `hwdec=d3d11va,d3d11va-copy,no`: native D3D11 decoding, copy-back decoding, then software decoding. The active decoder and dropped-frame counters must be recorded during hardware acceptance; a configured preference does not prove hardware decoding.

This replaces an OpenGL render path that shared a texture with D3D11 through `WGL_NV_DX_interop2` and copied it into the backbuffer each frame. That needed a driver extension and a hidden WGL window, and kept mpv on its older renderer.

Windows PiP is intentionally unavailable. Its button, key binding, shortcut-help row and action handler are gated out, along with the PiP window module. Windows `Surface::move_to` remains unsupported and is not a fallback rendering path.

## Ownership, threading and teardown

`Surface` borrows the gpui HWND; it does not own or destroy that window. `Renderer` moves to the render thread before initialization. Its COM apartment, D3D11 device/context and composition objects are created, used and dropped on that thread. The HWND must remain alive until mpv teardown has joined rendering.

`Runtime` owns the composition objects, D3D11 context and device, and COM apartment, dropped in that order. Composition teardown detaches its root and commits; the apartment is uninitialized last. mpv holds its own reference to the device until the render context is freed, which happens before the renderer drops. Failed partial initialization unwinds through these owned resources.

`Mpv::drop` signals stop, wakes and joins the worker threads, and destroys the mpv handle only after the render thread has freed the mpv render context and dropped its renderer. Dropping the Windows `Surface` restores the cursor.

## Failure handling

Initialization errors are returned to player creation and logged. Drawing checks device removal, resize, mpv's render result and presentation. Minimized windows skip frames. A rendering failure is logged and delivered as a player error, stops the render loop and tells the user to close and reopen the player to retry. Reopening creates fresh resources; automatic device recreation is not implemented. Resize clears and flushes the device context before resizing the buffers, so nothing still refers to a backbuffer.

Ticket 06 device-loss recreation remains an explicit limitation. mpv's render context is bound to the D3D11 device, so recovery means freeing the context and creating both again. The current implementation does not attempt speculative retries.

If hardware validation shows this bottom-target design is a no-go, the fallback is a gpui fork with an external-texture element. That is a contingency, not an implemented or selected alternative. Do not introduce the fork merely because GPU evidence is unavailable.

## libmpv dependency and distribution

libmpv is a pinned prebuilt package (`scripts/windows-deps.json`). It is built with Vulkan and hard-imports `vulkan-1.dll`, so a Vulkan loader ships beside it, but the Windows backend described above is still the only presentation path tbis uses. `libmpv-2.dll` sits beside `tbis.exe` in the flat zip the updater expects, and distribution must satisfy [ADR-0004](0004-bundle-libmpv-and-license-as-gpl.md). The build recipe, pins, import gates and CI evidence live in [Windows builds and releases](../windows-build.md).

## Acceptance evidence still required

See the [Windows validation matrix](../windows.md). Intel, AMD and NVIDIA playback/composition evidence, decoder selection, shader application, screenshots, device-loss recovery by reopening, and window-chrome acceptance are all unverified. Keep this ADR proposed until ticket 05 supplies hardware evidence; do not infer acceptance from compilation or a non-GPU self-test.
