# Playback benchmark

This is the repeatable protocol for measuring how quickly and how cheaply tbis plays. Later playback work is judged against it. The instrumentation is opt-in, local and logs only. No results have been recorded yet; every case below is **unrun** until a run is written into [Results](#results).

## Instrumentation

Run tbis with `TBIS_PLAYBACK_BENCH=1`. Without it, nothing below runs, and mpv is set up exactly as usual. It logs to stderr (on Windows, to the log file described in [windows.md](windows.md#logs)):

| Line | Meaning |
| --- | --- |
| `bench: play first frame N ms` | From the Player opening for an item to the first new video frame handed to the platform for presentation. Play on a Movie or Episode opens the Player in the same event as the click. Play on a Series first waits for the Next Up lookup, and that lookup is not counted. |
| `bench: seek first frame N ms` | From any seek command (seek bar release, arrow keys, chapters, skip button, auto-skip, media keys) to the first frame mpv shows after it. Under mpv's default `hr-seek`, absolute seeks land on the exact frame and relative seeks (arrow keys) on a keyframe. This times the seek; it does not check where it landed. A seek that fails or reaches the end of the file logs nothing. |
| `bench: episode first frame N ms` | From switching to the next or previous Episode, including Autoplay, to the new Episode's first frame. This includes its playback-info request. |
| `bench: reload first frame N ms` | From a quality change or Retry, which restarts the same item, to its first frame. |
| `bench: route ROUTE` | How the server delivers the file: `Direct play`, `Remux`, `Audio conversion`, `Video conversion`, or `Server stream (conversion unknown)`. The last is a server stream whose URL does not prove what it converts; record Playback Info and server evidence for it. |
| `bench: output \| ...` | For each file, once its first frame is up: container, codec, size, pixel format, primaries and transfer, the active hardware decoder (`no` is software), the renderer's output format and transfer, and the audio codec and output. |
| `bench: stall N ms` | Each time playback paused to refill its cache (`paused-for-cache`). Buffering during a start or a seek counts toward that start or seek, not as a stall. |
| `bench: file end \| stalls N total N ms \| dropped vo N decoder N` | Totals for each file when it ends. |

`TBIS_FRAME_STATS=1` adds frame pacing, render phases and mpv's per-pass GPU time every 5 seconds. Use it only in its own runs, because it turns on mpv's advanced render control.

`sh scripts/bench-summary.sh case-*.log` prints per action the run count, median, minimum, maximum and spread, and a p90 only from 20 runs. It also prints routes, stalls and dropped frames.

### What the first-frame marker measures

The render thread timestamps a frame after the platform has accepted it for presentation: on macOS after the Metal `presentDrawable` command buffer is committed, and after `mpv_render_context_report_swap` elsewhere. Scan-out follows within about one display refresh. Frames count only after mpv reports the matching file start (`START_FILE`) or seek (`SEEK`). mpv draws the first frame after a start or seek before it reports playback restart, so the marker takes the last frame presented between those two events, or the next one if the restart event arrives first. This keeps the old file's frames, and frames from before the seek, out of the count. If the event thread handles the restart late, later frames replace the first one and the figure grows by whole frames; the screen-recording check below catches that. `FILE_LOADED` and the window appearing are not used.

Both properties still need runtime evidence before the numbers can be trusted:

1. **Marker is presentation.** Record the screen at 120 fps or more, together with a visible click (or a high-speed camera on the display). For at least 10 Play and 10 seek runs, the frame count from click to the first new video frame must agree with the logged figure to within one display refresh plus one recording frame.
2. **Instrumentation is not material.** Run the same case 10 times with and 10 times without `TBIS_PLAYBACK_BENCH`, timed by screen recording. The medians must differ by less than the spread. Average power and dropped frames (from `TBIS_FRAME_STATS` or the session-close log line) must stay within run-to-run noise.

## Outside the app

- **Client power and memory.** macOS: `sudo powermetrics --samplers cpu_power,gpu_power -i 1000`, plus `top -l 0 -s 1 -stats pid,cpu,mem` over the client's whole process tree. Linux: RAPL (`perf stat -e power/energy-pkg/`) where it is available, plus `pidstat -r -u 1`. Windows: Windows Performance Recorder or Intel Power Gadget, plus Process Explorer. Sample for 3 minutes of playback from 10:00 after a 15-second warm-up, and for 60 seconds idle on the home screen, the same as the README figures.
- **Server FFmpeg work.** Record whether an `ffmpeg` process ran for the session, with its arguments (Jellyfin's transcode log in the server's log directory), and the `TranscodingInfo` of the session from `GET /Sessions` (`IsVideoDirect`, `IsAudioDirect`, `TranscodeReasons`). Sample the server's CPU, and its GPU if hardware transcoding is on, at the same interval as the client.
- **Constrained links.** macOS: Network Link Conditioner. Linux: `tc qdisc add dev <if> root netem rate 20mbit delay 40ms`. Windows: clumsy. Record the exact profile.
- **Controlled transport failure.** While playing, block the server port for 10 seconds (`pfctl` on macOS, `iptables`/`nft` on Linux, Windows Firewall) and then unblock it. Record the stalls, whether playback resumed, the error shown, and the position.
- **Genuine unsupported route.** Use a file the client cannot decode and the server will not stream unchanged, for example VVC or a codec disabled in the server's encoding settings. Record what the user sees and the server work.

## Matrix

**Media.** Use one clip per row, each at least 2 minutes long. Record its SHA-256 (`shasum -a 256`), container, codecs, bitrate and size. Keep the clips local and never share paths or server URLs.

| Clip | Purpose |
| --- | --- |
| H.264 SDR 1080p, AAC stereo | Baseline |
| HEVC Main 10 4K SDR | 10-bit decode |
| AV1 10-bit 4K | AV1 decode, or software fallback where there is no hardware |
| High-bitrate 4K remux (60 Mbps or more, TrueHD or DTS-HD) | Transport and cache |
| Multiple editions (two media sources) and several audio tracks | Media source identity, track switching |
| Text subtitles: ASS (styled) and SRT external sidecar | Subtitle path |
| PGS image subtitles | Bitmap subtitles |
| HDR10 and HLG | HDR output |
| Dolby Vision profile 8.1 and profile 5 | Dolby Vision file compatibility, separate from display output (ticket 13) |

**Actions per clip.** Play from the start, play from a resume point, 10 seeks (5 short relative, 5 absolute far ones, both directions, and some while paused), and the next Episode where the clip is part of a series.

**Conditions.**

- Cold start: the app has just launched and the clip has not been played since the server restarted. Warm start: replayed right afterwards.
- Wired LAN, and a constrained link (20 Mbit/s with 40 ms delay, plus one below the clip's bitrate).
- Two passes:
  1. **Stock defaults.** Each client as shipped, with the default quality setting, so the server picks the route. This measures the whole system, including server FFmpeg.
  2. **Identical streams.** Every client is forced onto the same resolved stream (the same route and bitrate, confirmed in `/Sessions`). This measures client cost alone.

**Clients.** tbis, the current Jellyfin Desktop, jellyfin-mpv-shim where it is supported, and a Mac reference player (IINA or QuickTime with the same local file) when one is available. Clients that do not log first-frame times are timed by screen recording.

**Platforms.** macOS (Apple silicon), Windows (Intel, AMD and NVIDIA GPUs) and Linux (Wayland and X11, VA-API). A platform with no recorded run stays **unverified**; a successful build is not evidence.

## Recording a run

Fix the hardware, server, media, transport and display within a comparison. For each case, record:

- **Client:** app and version, and the commit (`git rev-parse --short HEAD`). For tbis, the shipped artifact, or `cargo build --release`.
- **Server:** Jellyfin version, transcoding settings and hardware acceleration, and the server's hardware.
- **Client hardware:** model, OS version, GPU and driver, display model, resolution, refresh rate, scale, and whether the display was in HDR/EDR mode.
- **Media and setup:** the clip's SHA-256, the link profile, cold or warm, the pass, and the number of runs.
- **Measurements:** the median, minimum, maximum and spread for each action. Give tail figures (p90) only from 20 runs or more.
- **Facts from the logs:** the decoder and output (the `bench: output` line), the route, stalls, dropped frames, client power and memory, and server FFmpeg work.

Do at least 5 runs per case before any figure is quoted, and 20 before a tail figure is quoted. Store raw logs privately and quote only the summarized numbers. Never include tokens, server URLs, user names or file paths.

## Regression limits

Limits are set from the first recorded baseline, before any optimization ticket (07, 08, 10) lands. They can only be tightened after that. For each case, the limit is the baseline median plus the larger of twice the baseline spread or 10%. A change that pushes a median past its limit fails ticket 15's release gate unless it is explained and accepted there.

| Case | Baseline median | Spread | Limit |
| --- | --- | --- | --- |
| *(none recorded)* | | | |

## Results

No runs have been recorded yet.

| Date | Client build | Server build | Platform / hardware / display | Clip SHA-256 (first 12) | Pass | Link | Cold/warm | Action | n | Median | Min–max | Spread | Decoder / output | Route | Stalls | Dropped | Power | Memory | Server FFmpeg |
| --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |
