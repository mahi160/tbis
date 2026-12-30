# tbis

A native macOS, Windows and Linux (Wayland) client for [Jellyfin](https://jellyfin.org), built with [GPUI](https://gpui.rs) and playing video through an embedded [mpv](https://mpv.io).

## Install

With [Homebrew](https://brew.sh), which also handles the Gatekeeper step below:

```sh
brew install --cask mahi160/tbis/tbis
```

Or by hand:

1. Download the latest `tbis-*-macos-arm64.zip` from [Releases](https://github.com/mahi160/tbis/releases). It needs an Apple Silicon Mac running macOS 15 or later.
2. Unzip it and move `tbis.app` to your Applications folder.
3. Open it once. macOS will say it can't check the app for malicious software, because tbis isn't signed with an Apple Developer ID yet. To allow it, do one of the following:
   - Open **System Settings → Privacy & Security**, scroll down to the message about tbis, and click **Open Anyway**.
   - Or run this in Terminal:

     ```sh
     xattr -dr com.apple.quarantine /Applications/tbis.app
     ```

You only need to do this once. The app bundles everything it needs, including mpv, so you don't need Homebrew.

### Windows 10/11 (x86_64)

1. Download `tbis-*-windows-x86_64.zip` from [Releases](https://github.com/mahi160/tbis/releases).
2. Extract the whole zip into a folder you can write to, and run `tbis.exe`.

### Linux (x86_64, Wayland)

On Ubuntu 24.04 or newer, or Debian 13 or newer:

1. Download `tbis-*-linux-amd64.deb` from [Releases](https://github.com/mahi160/tbis/releases).
2. Install it, which also installs your distribution's mpv libraries:

   ```sh
   sudo apt install ./tbis-*-linux-amd64.deb
   ```

On other distributions, [build from source](#build-from-source).

The Linux build is untested on real desktops and needs a native Wayland session; X11 is not supported yet. It doesn't update itself: install a newer `.deb` the same way. If you used the Flatpak of an earlier release, remove it and sign in again.

The `*-sources.tar` files contain the macOS build's GPL sources; Windows includes its source offer in `components/sources.txt`. You don't need these to run the app. Windows playback has been reported working; broader GPU and codec coverage remains unverified. When a video fails, the log is at `%APPDATA%\tbis\tbis.log`. See [Windows builds and releases](docs/windows-build.md) for installation details and status.

## Updates

This is for the macOS app and the Windows zip; the Linux package is updated by hand. tbis checks for a newer release each time it starts, and you can check yourself with **Check for Updates…** in the user menu. When you accept an update, tbis downloads it, checks it against the checksum GitHub records for the release, replaces the app, and restarts. Updates installed this way don't need the Gatekeeper step again. If tbis is in a folder you can't write to, the update fails and you can download it from Releases instead.

## Performance

### Compared with other Jellyfin clients

tbis 0.4.0 against Jellyfin Media Player 1.12.0, jellyfin-mpv-shim 3.2.0, and Moonfin 2.7.0, measured in October 2026 on a MacBook Air M4 (16 GB, macOS 27.2, plugged in).

The test movie was *Men in Black* (1997), a 67 Mbps 4K HEVC Dolby Vision file with TrueHD Atmos audio. With default settings, only tbis played it directly. The server converted it to a 14 Mbps H.264 stream for the other clients. To compare like with like, tbis was also measured playing that same converted stream.

```mermaid
xychart-beta
    title "Power while playing the same 14 Mbps stream (mW, lower is better)"
    x-axis [tbis, "Jellyfin Media Player", "mpv-shim", Moonfin]
    y-axis "mW" 0 --> 2200
    bar [1559, 1580, 2073, 1362]
```

```mermaid
xychart-beta
    title "Startup to first window (ms, lower is better)"
    x-axis [tbis, "Jellyfin Media Player", Moonfin]
    y-axis "ms" 0 --> 900
    bar [94, 851, 671]
```

```mermaid
xychart-beta
    title "Memory while idle on the home screen (MB, lower is better)"
    x-axis [tbis, "Jellyfin Media Player", "mpv-shim", Moonfin]
    y-axis "MB" 0 --> 800
    bar [258, 461, 416, 775]
```

| | tbis | Jellyfin Media Player | mpv-shim | Moonfin |
|---|---|---|---|---|
| Plays the 4K file directly | yes | no | no | no |
| CPU while playing | 24% | 35% | 25% | 11% |
| CPU while idle | 2.3% | 1.7% | 0.3% | 32% |

Playing the original 4K file, tbis used 32% CPU and the Mac drew 1918 mW.

**Verdicts.**

- **tbis** is the only one that played the 4K Dolby Vision file directly. It started about 7 to 9 times faster than the others and used the least memory at idle. On the same stream it used about 30% less CPU than Jellyfin Media Player.
- **Jellyfin Media Player** idles well, but it used the most CPU while playing, and it can't play this file directly.
- **mpv-shim** idles the lightest. While it played, the Mac drew the most power, and this test doesn't show why.
- **Moonfin** plays the most efficiently, because on macOS it hands video to Apple's AVPlayer (through [AetherEngine](https://github.com/superuser404notfound/AetherEngine)) instead of mpv. That comes from the video engine, not from Flutter. Its home screen is the heaviest: it kept the GPU about 83% busy while idle.

<details>
<summary>How it was measured</summary>

Each client's whole process tree was sampled once a second, for 3 minutes of playback from 10:00 after a 15-second warm-up, and for 60 seconds idle on the home screen. CPU and memory come from `top`. Power covers the CPU and GPU of the whole Mac and comes from `powermetrics`. Each run was done once, so differences of a few percent are noise. The server's conversion work isn't counted. Jellyfin Desktop 2.0 was installed but not measured.

</details>

### Compared with Photon

This compares tbis with Photon during playback of the same movie, fullscreen, on macOS. Each app was sampled once for 60 seconds with `top -l 31 -s 2`, and only the main process was measured.

| Metric | tbis | Photon |
|---|---|---|
| CPU average | 10.7% | 37.1% |
| CPU peak | 28.7% | 101.7% |
| Energy Impact average | 10.7 | 37.3 |
| Memory footprint | 1385 MB | 409 MB |
| Resident memory (RSS) | 247 MB | 277 MB |
| Threads | 27 | 44 |

These numbers are rough. Energy Impact is an estimate from macOS, not a measurement in watts. The run did not confirm that both apps used the same codec, resolution, or hardware decoding. tbis had been running for a while before the test, so its memory footprint may include cached images.

## Build from source

On macOS, you need stable Rust and Homebrew. From the repository root, use the same native prerequisites and libarchive discovery path as Release CI:

```sh
brew install mpv pkgconf
export PKG_CONFIG_PATH="$(brew --prefix libarchive)/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
cargo build --release --locked
cargo test --release --locked
cargo run --release         # run straight from the build
sh scripts/bundle.sh        # build a self-contained target/tbis.app
```

Homebrew does not link libarchive into its prefix, but mpv's pkg-config metadata requires it. The export makes it discoverable in the current shell while preserving any existing `PKG_CONFIG_PATH`; no global linking or hardcoded Homebrew path is needed.

On Windows, run this in PowerShell 7 from an x64 Visual Studio developer environment. See [Windows builds and releases](docs/windows-build.md) for prerequisites:

```powershell
./scripts/setup-windows-deps.ps1  # fetches pinned libmpv, sets MPV_LIB_DIR and adds its DLL to PATH
cargo run --release --locked
```

### Linux build and test (Ubuntu 24.04, x86-64)

From a fresh Ubuntu 24.04 x86-64 machine, run:

```sh
sudo apt-get update
sudo apt-get install -y git curl ca-certificates
git clone https://github.com/mahi160/tbis.git
cd tbis
sudo sh scripts/setup-linux-deps.sh
installer=$(mktemp)
curl --proto '=https' --tlsv1.2 -fsSLo "$installer" https://sh.rustup.rs &&
    sh "$installer" -y --profile minimal --default-toolchain 1.101.0
rm -f "$installer"
. "$HOME/.cargo/env"
cargo build --release --locked
cargo test --release --locked
```

The Linux CI job uses the same Ubuntu version, native dependencies, and Rust toolchain. The setup installs the native compiler, CMake for AWS-LC, Fontconfig and XCB/XKB for GPUI, and libmpv for playback. Ubuntu's `libmpv-dev` also pulls in the Wayland and EGL development packages.

On a Debian-based system, `sh scripts/bundle-linux.sh` then builds the `.deb`. This is a build and test check, not verification of playback on a Linux desktop. See [Wayland validation](docs/linux-wayland-validation.md) for that.

### Platform development notes

- [Render Windows video beneath gpui with D3D11 and DirectComposition](docs/adr/0007-windows-video-surface.md) is proposed pending native hardware evidence. Use [Windows builds and releases](docs/windows-build.md) for current native build requirements.

## Releases

Pushing to the `prod` branch (or deliberately dispatching Release on `prod`) runs `.github/workflows/release.yml`. It works out the next version, then builds macOS, Windows and Linux in parallel from that one revision. Only when all three succeed does it sign the macOS and Windows zips, push the tag and publish the release with every download (macOS also its GPL source archive).

The app installs an update only if its `.sig` matches `assets/update-public-key.hex`. `scripts/sign-release.sh` signs with the private key in the `TBIS_UPDATE_SIGNING_KEY` secret; `.scratch/setup-update-signing.sh` creates the pair. Keep a copy of the private key: installed apps can't update to a release signed with any other.

If publishing fails part way, use **Re-run failed jobs** on that run, never "Re-run all jobs" (which would prepare another version). `scripts/publish-release.sh` keeps the tag and every asset already up, uploads the rest, and stops if anything differs; the release stays a draft until it is complete. A run whose artifacts have expired can't be resumed: delete its draft release, and the next release takes the following version.

The version is bumped from the commit messages since the last release:

- a breaking change (`feat!:` or `BREAKING CHANGE`) bumps the major version
- any `feat:` commit bumps the minor version
- anything else bumps the patch version

The first release has no earlier tag to bump from, so it uses the version in `Cargo.toml` as is.

### Betas

Merging to `main` runs `.github/workflows/beta.yml`, which builds macOS, Windows and Linux and replaces the one [beta prerelease](https://github.com/mahi160/tbis/releases/tag/beta). A beta installs beside the stable app, keeps its own sign-in and settings, and doesn't update itself; tbis never offers it as an update. Changes to docs alone publish nothing. To build just the macOS beta on your Mac, run `sh scripts/beta.sh`.

## License

tbis is licensed under the [GNU General Public License v3.0 or later](LICENSE). The app bundles GPL builds of mpv and FFmpeg (see [ADR-0004](docs/adr/0004-bundle-libmpv-and-license-as-gpl.md)). macOS releases include a corresponding source archive; the Windows zip names where its sources are published in `components/sources.txt`. License files are in `tbis.app/Contents/Resources/licenses` on macOS and `licenses/` beside `tbis.exe` on Windows. The Windows build and provenance pipeline is documented in [Windows builds and releases](docs/windows-build.md).
