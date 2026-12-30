//! mpv's render thread: drives the render loop, feeding `frame_stats` with
//! `TBIS_FRAME_STATS=1`.

use super::bench::Bench;
use super::frame_stats::{FrameStats, spawn_pass_logger};
use super::{Extent, Handle, MpvEvent, PlayerEvent, VideoSize, skip_frame};
use crate::platform::video;

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use futures::channel::mpsc::UnboundedSender;
use libmpv_sys::*;

/// Milliseconds a renderer spent in each named phase of the frame it just drew, filled
/// only while frame stats are on.
pub type Phases = Vec<(&'static str, f64)>;

/// Wakes render thread when mpv has a new frame or the size changed.
#[derive(Default)]
pub(super) struct Waker {
    ready: Mutex<bool>,
    cv: Condvar,
    held: AtomicBool,
}

impl Waker {
    /// While held, frames are dropped and the screen keeps its last one.
    pub(super) fn hold(&self, held: bool) {
        self.held.store(held, Ordering::SeqCst);
        self.notify();
    }

    pub(super) fn notify(&self) {
        *self.ready.lock().unwrap_or_else(PoisonError::into_inner) = true;
        self.cv.notify_one();
    }

    fn wait(&self, timeout: Duration) {
        let guard = self.ready.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut guard, _) = self
            .cv
            .wait_timeout_while(guard, timeout, |ready| !*ready)
            .unwrap_or_else(PoisonError::into_inner);
        *guard = false;
    }
}

unsafe extern "C" fn on_render_update(ctx: *mut c_void) {
    unsafe { &*(ctx as *const Waker) }.notify();
}

pub(super) fn render_thread(
    mpv: Handle,
    mut renderer: video::Renderer,
    video: VideoSize,
    stop: Arc<AtomicBool>,
    ready: mpsc::Sender<Result<(), String>>,
    events: UnboundedSender<MpvEvent>,
    bench: Option<Arc<Bench>>,
) {
    let VideoSize { size, waker } = video;
    let ctx = match renderer.init(mpv) {
        Ok(ctx) => ctx,
        Err(err) => {
            crate::log::write(&format!("video initialization failed: {err}"));
            let _ = ready.send(Err(err));
            return;
        }
    };
    unsafe {
        mpv_render_context_set_update_callback(
            ctx,
            Some(on_render_update),
            Arc::as_ptr(&waker) as *mut c_void,
        )
    };
    let _ = ready.send(Ok(()));

    let mut drawn_size = Extent::default();
    let mut stats = FrameStats::from_env();
    let mut phases = Phases::new();
    let pass_logger = stats
        .is_some()
        .then(|| spawn_pass_logger(mpv, stop.clone()));
    while !stop.load(Ordering::SeqCst) {
        if let Some(stats) = &mut stats {
            stats.maybe_log(drawn_size);
        }
        waker.wait(Duration::from_millis(250));
        let flags = unsafe { mpv_render_context_update(ctx) };
        let new_frame = flags & mpv_render_update_flag_MPV_RENDER_UPDATE_FRAME as u64 != 0;
        let extent = *size.lock().unwrap_or_else(PoisonError::into_inner);
        if extent.width <= 0 || extent.height <= 0 || waker.held.load(Ordering::SeqCst) {
            if new_frame {
                skip_frame(ctx); // drain, else mpv stalls waiting for render
            }
            continue;
        }
        let start = stats.is_some().then(Instant::now);
        let timed = stats.is_some().then(|| {
            phases.clear();
            &mut phases
        });
        let drawn = if new_frame || drawn_size != extent {
            match renderer.draw(ctx, extent, timed) {
                Ok(drawn) => drawn,
                Err(error) => {
                    skip_frame(ctx);
                    crate::log::write(&error);
                    let failed = MpvEvent::Player(PlayerEvent::RenderFailed(error));
                    let _ = events.unbounded_send(failed);
                    break;
                }
            }
        } else {
            false
        };
        if drawn {
            drawn_size = extent;
            unsafe { mpv_render_context_report_swap(ctx) };
            if new_frame && let Some(bench) = &bench {
                bench.presented(Instant::now());
            }
            if let (Some(stats), Some(start)) = (&mut stats, start) {
                stats.frame(start, &phases);
            }
        }
    }

    unsafe {
        mpv_render_context_set_update_callback(ctx, None, std::ptr::null_mut());
        mpv_render_context_free(ctx);
    }
    if let Some(logger) = pass_logger {
        let _ = logger.join();
    }
    // renderer drops here, freeing its GL/GPU objects
}
