# Dependencies

`sh scripts/versions.sh` prints what is pinned against the newest release. Run it before a release, or when upgrading.

| What | Pinned in | Upgrade notes |
|---|---|---|
| `gpui-kit` | `Cargo.toml`, plus the tag of `gpui-kit-native-http` | Move both together. Read the release's "GPUI upgrade" section. |
| `gpui` | `gpui-kit` | Official GPUI, not GPUI Fast. |
| `gpui_renderer_d3d11` | `vendor/`, one changed line | Redo the patch on a new version: `directx_renderer.rs`, `CreateTargetForHwnd` (ADR-0007). The Windows self-test must still pass. Update the version in `scripts/bundle-windows.ps1`. |
| mpv, macOS | whatever Homebrew has when `scripts/bundle.sh` runs | Nothing to do. |
| mpv, Linux | the user's distro (`.deb`) | Code must keep working with the oldest offered: Ubuntu 24.04's mpv 0.37. A startup option it lacks is logged and skipped, so the subtitle background box does nothing there. |
| libmpv, Windows | `scripts/windows-deps.json` | A shinchiro build; upload it with `.github/workflows/mirror-windows-deps.yml` before pinning, as upstream deletes old ones. |
| Vulkan-Loader, Windows | `scripts/windows-deps.json` | Built from source; update both SHA-256s. |
| `libmpv-sys` | `Cargo.toml` | Unmaintained since 2020; newer API constants are declared in `src/mpv/mod.rs`. |
| Rust | `rust-toolchain.toml`, `.github/actions/linux-build`, `README.md` | |

Held back because `gpui` 0.3.0 and `gpui-kit` are built on the older version, so moving would compile a second copy or not work at all: `windows` (0.62), `zbus` (5), `reqwest` (0.12), and the `wayland-*`, `khronos-egl` and `objc2-*` crates. Check again on each `gpui` upgrade.
