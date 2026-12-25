//! `TBIS_FRAME_STATS=1` diagnostics: frame pacing and render pass timings in the log.

use super::render::Phases;
use super::{Extent, Handle, get_string, node};

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libmpv_sys::*;

pub(super) fn millis(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.
}

/// Frame pacing, drop counts and renderer phases, logged every 5 seconds with
/// `TBIS_FRAME_STATS=1`.
pub(super) struct FrameStats {
    since: Instant,
    frames: u32,
    draw_total: Duration,
    draw_max: Duration,
    last_frame: Option<Instant>,
    gap_max: Duration,
    /// Per-phase totals, in the order the renderer first reported them.
    phases: Vec<(&'static str, Timing)>,
}

#[derive(Default)]
struct Timing {
    total: f64,
    max: f64,
    count: u32,
}

impl std::fmt::Display for Timing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let avg = self.total / f64::from(self.count.max(1));
        write!(f, "avg {avg:.2}ms max {:.2}ms", self.max)
    }
}

impl FrameStats {
    pub(super) fn from_env() -> Option<Self> {
        frame_stats_enabled().then(Self::new)
    }

    fn new() -> Self {
        Self {
            since: Instant::now(),
            frames: 0,
            draw_total: Duration::ZERO,
            draw_max: Duration::ZERO,
            last_frame: None,
            gap_max: Duration::ZERO,
            phases: Vec::new(),
        }
    }

    /// A frame was presented; its draw began at `start` and spent `phases`.
    pub(super) fn frame(&mut self, start: Instant, phases: &Phases) {
        let now = Instant::now();
        let draw = now - start;
        self.frames += 1;
        self.draw_total += draw;
        self.draw_max = self.draw_max.max(draw);
        if let Some(last) = self.last_frame {
            self.gap_max = self.gap_max.max(now - last);
        }
        self.last_frame = Some(now);
        for &(name, ms) in phases {
            let index = match self.phases.iter().position(|(n, _)| *n == name) {
                Some(index) => index,
                None => {
                    self.phases.push((name, Timing::default()));
                    self.phases.len() - 1
                }
            };
            let timing = &mut self.phases[index].1;
            timing.total += ms;
            timing.max = timing.max.max(ms);
            timing.count += 1;
        }
    }

    /// Timings only: mpv properties are read by `spawn_pass_logger`, since the render
    /// thread must never wait on the mpv core (render.h, advanced control).
    pub(super) fn maybe_log(&mut self, size: Extent) {
        let elapsed = self.since.elapsed();
        if elapsed < Duration::from_secs(5) {
            return;
        }
        if self.frames > 0 {
            crate::log::write(&self.summary(size, elapsed));
        }
        let last_frame = self.last_frame;
        *self = Self::new();
        self.last_frame = last_frame;
    }

    fn summary(&self, size: Extent, elapsed: Duration) -> String {
        let phases: String = self
            .phases
            .iter()
            .map(|(name, timing)| format!(" | {name} {timing}"))
            .collect();
        format!(
            "frame stats: {}x{} | {} frames, {:.1} fps | draw avg {:.2}ms max {:.2}ms | longest gap {:.1}ms{phases}",
            size.width,
            size.height,
            self.frames,
            f64::from(self.frames) / elapsed.as_secs_f64(),
            millis(self.draw_total) / f64::from(self.frames),
            millis(self.draw_max),
            millis(self.gap_max),
        )
    }
}

pub(super) fn frame_stats_enabled() -> bool {
    std::env::var_os("TBIS_FRAME_STATS").is_some()
}

/// Logs `log_render_passes` every 5 seconds until `stop`. Off the render thread: with
/// advanced control, mpv answers `vo-passes` on the render thread, so asking from it
/// would deadlock.
pub(super) fn spawn_pass_logger(mpv: Handle, stop: Arc<AtomicBool>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let tick = Duration::from_millis(100);
        let mut waited = Duration::ZERO;
        while !stop.load(Ordering::SeqCst) {
            std::thread::sleep(tick);
            waited += tick;
            if waited >= Duration::from_secs(5) {
                waited = Duration::ZERO;
                log_render_passes(mpv);
            }
        }
    })
}

/// GPU time of each render pass for fresh frames (`vo-passes`), with the source format
/// and the scalers in effect, so render settings can be compared.
fn log_render_passes(mpv: Handle) {
    let get = |name: &str| get_string(mpv, name).unwrap_or_else(|| "?".into());
    // only the whole node resolves; `vo-passes/fresh/N/...` sub-paths fail as strings
    let fresh =
        node::read(mpv, c"vo-passes", |passes| unsafe { fresh_passes(passes) }).unwrap_or_default();
    let total: f64 = fresh.iter().map(|(_, ms)| ms).sum();
    let passes: Vec<String> = fresh
        .iter()
        .map(|(desc, ms)| format!("{desc} {ms:.2}"))
        .collect();
    crate::log::write(&format!(
        "render passes: {}x{} {} {} | fps {} | dropped vo {} decoder {} | hwdec {} | scale {} dscale {} cscale {} | total {total:.2}ms | {}",
        get("video-params/w"),
        get("video-params/h"),
        get("video-params/pixelformat"),
        get("video-params/gamma"),
        get("container-fps"),
        get("frame-drop-count"),
        get("decoder-frame-drop-count"),
        get("hwdec-current"),
        get("scale"),
        get("dscale"),
        get("cscale"),
        passes.join("; "),
    ));
}

/// `(description, average ms)` of each pass in a `vo-passes` node's `fresh` list.
///
/// # Safety
/// `node` must be a node filled by `mpv_get_property` and not yet freed.
unsafe fn fresh_passes(node: &mpv_node) -> Vec<(String, f64)> {
    let Some(fresh) = (unsafe { node::get(node, "fresh") }) else {
        return Vec::new();
    };
    unsafe { node::list(fresh) }
        .iter()
        .map(|pass| {
            let desc = unsafe { node::string(pass, "desc") }.unwrap_or_default();
            let avg_ns = unsafe { node::int(pass, "avg") }.unwrap_or(0);
            (desc, avg_ns as f64 / 1e6)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{Extent, FrameStats};
    use std::time::{Duration, Instant};

    #[test]
    fn renderer_phases_join_the_frame_stats_line() {
        let mut stats = FrameStats::new();
        let start = Instant::now();
        let (render, wait) = ("mpv GL render", "wait for drawable");
        stats.frame(start, &vec![(render, 2.), (wait, 1.)]);
        // a phase first reported later (copy GPU of the previous frame) is still kept
        stats.frame(start, &vec![(render, 4.), (wait, 3.), ("copy GPU", 0.5)]);
        let size = Extent {
            width: 1920,
            height: 1080,
            ..Extent::default()
        };
        let line = stats.summary(size, Duration::from_secs(5));
        let phases = line.split_once("longest gap").unwrap().1;
        let head = "frame stats: 1920x1080 | 2 frames, 0.4 fps";
        assert!(line.starts_with(head), "{line}");
        assert!(
            phases.ends_with(concat!(
                " | mpv GL render avg 3.00ms max 4.00ms",
                " | wait for drawable avg 2.00ms max 3.00ms",
                " | copy GPU avg 0.50ms max 0.50ms",
            )),
            "{line}"
        );
    }
}
