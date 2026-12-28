//! Quit and window close for `AppView`: unsaved mpv.conf edits and playback reports
//! are dealt with first.

use super::updates::Install;
use super::*;
use crate::components::dialog::unsaved_mpv_dialog;

/// How long a quit that was asked for waits for playback reports: past GPUI's own 200 ms,
/// and under the five seconds an updated app waits for this one to go.
const QUIT_DRAIN: Duration = Duration::from_secs(3);

impl AppView {
    /// Registers the quit and close handlers for `window`.
    pub(super) fn register_quit(window: &mut Window, cx: &mut Context<Self>) {
        let main_window = window.window_handle();
        let weak = cx.weak_entity();
        let request_quit = move |cx: &mut App| {
            let weak = weak.clone();
            // The window may still be borrowed by the key dispatch, including from PiP.
            cx.defer(move |cx| {
                main_window
                    .update(cx, |_, window, cx| {
                        weak.update(cx, |this, cx| {
                            if this.allow_quit(window, cx) {
                                this.quit_after_reports(cx);
                            }
                        })
                        .ok();
                    })
                    .ok();
            });
        };
        let request_close = request_quit.clone();
        // `App`'s global handlers, not `Context::on_action`, which shadows it
        App::on_action(cx, move |_: &crate::Quit, cx| request_quit(cx));
        // PiP consumes CloseWindow itself before it reaches the global handler.
        App::on_action(cx, move |_: &crate::CloseWindow, cx| request_close(cx));

        // Best effort, within GPUI's short shutdown allowance, for OS shutdown paths that
        // cannot be interrupted here. A quit that was asked for has drained by now.
        cx.on_app_quit(|this, cx| {
            this.mpv_conf.update(cx, MpvConfigDraft::flush);
            let report = this.prepare_quit(cx);
            async move {
                if let Some(report) = report {
                    report.await;
                }
            }
        })
        .detach();
        // Window close (red button): kept open until the reports are away, as the window
        // and this view are gone before `on_app_quit` runs.
        let weak = cx.entity().downgrade();
        window.on_window_should_close(cx, move |window, cx| {
            weak.update(cx, |this, cx| {
                if this.allow_quit(window, cx) {
                    this.quit_after_reports(cx);
                }
                false
            })
            .unwrap_or(true)
        });
    }

    /// Quits once the server has the last playback report, or after [`QUIT_DRAIN`]. Asked
    /// again meanwhile, quits at once.
    pub(super) fn quit_after_reports(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.quitting, true) {
            cx.quit();
            return;
        }
        let Some(reports) = self.prepare_quit(cx) else {
            cx.quit();
            return;
        };
        let deadline = cx.background_executor().timer(QUIT_DRAIN);
        cx.spawn(async move |_, cx| {
            futures::future::select(std::pin::pin!(reports), deadline).await;
            cx.update(|cx| cx.quit());
        })
        .detach();
    }

    pub(super) fn allow_quit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.confirming_quit {
            return false;
        }
        // quitting now could leave half an app; the restart follows by itself
        if self.install == Install::Swapping {
            let note = Notification::info("Finishing the update. tbis restarts in a moment.");
            window.push_notification(note, cx);
            return false;
        }
        if self.mpv_conf.update(cx, MpvConfigDraft::flush) {
            return true;
        }

        self.confirming_quit = true;
        window.activate_window();
        let this = cx.weak_entity();
        window.open_alert_dialog(cx, move |alert, _, cx| {
            let (discard, close) = (this.clone(), this.clone());
            unsaved_mpv_dialog(
                alert,
                Box::new(move |_, _, cx| {
                    discard
                        .update(cx, |this, cx| {
                            this.mpv_conf.update(cx, MpvConfigDraft::clear_pending);
                            this.quit_after_reports(cx);
                        })
                        .ok();
                }),
                Box::new(move |_, _, cx| {
                    close
                        .update(cx, |this, _| this.confirming_quit = false)
                        .ok();
                }),
                cx,
            )
        });
        false
    }

    /// Saves volume/track prefs, finalizes an open Player's load and returns the wait
    /// for every queued playback report, including ones from an earlier close. Safe to
    /// call again, as `on_app_quit` does after a drain.
    fn prepare_quit(&mut self, cx: &mut Context<Self>) -> Option<impl Future<Output = ()> + use<>> {
        let mut reports = None;
        if let Screen::Main(main) = &self.screen {
            if let Some((player, _)) = &main.player {
                let closed = player.read(cx).remembered();
                self.config.volume = closed.volume;
                self.config.muted = closed.muted;
                self.config.set_track_prefs(closed.track_prefs);
                player.update(cx, |player, _| player.end_for_quit());
            }
            reports = Some(main.reports.flush());
        }
        // waited for: the process is about to go. A failure is logged by the writer.
        drop(self.writer.save_now(&self.config, "volume/window"));
        reports
    }
}
