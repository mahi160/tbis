//! What the server is owed for playback, and the one queue that sends it in order.

use std::collections::VecDeque;
use std::pin::pin;
use std::sync::Arc;

use futures::channel::mpsc::{self, UnboundedReceiver, UnboundedSender};
use futures::channel::oneshot;
use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::*;

use crate::jellyfin::{Api, PlaybackItem, Report};

/// Server update queued by a Player, carrying its own load's identity.
pub(super) enum Queued {
    Report {
        report: Report,
        item: Arc<PlaybackItem>,
        play_session_id: String,
        seconds: f64,
        paused: bool,
    },
    Played(Arc<PlaybackItem>),
    /// Encoder session of a load that never started, so no Stopped will release it.
    ReleaseEncoder(String),
    /// Marker: everything queued before it has been sent, superseded or has failed.
    Flushed(oneshot::Sender<()>),
}

impl Queued {
    async fn send(self, api: &Api) -> anyhow::Result<()> {
        match self {
            Self::Report {
                report,
                item,
                play_session_id,
                seconds,
                paused,
            } => {
                api.report(report, &item, &play_session_id, seconds, paused)
                    .await
            }
            Self::Played(item) => api.set_played(&item.id, true).await,
            Self::ReleaseEncoder(session) => api.stop_transcode(&session).await,
            Self::Flushed(done) => {
                // nobody waiting any more is fine
                let _ = done.send(());
                Ok(())
            }
        }
    }

    /// The pause state, if this is a Progress report for `session`.
    fn progress_of(&self, session: &str) -> Option<bool> {
        match self {
            Self::Report {
                report: Report::Progress,
                play_session_id,
                paused,
                ..
            } if play_session_id == session => Some(*paused),
            _ => None,
        }
    }
}

/// Adds `next` to the waiting messages, first dropping the Progress it makes obsolete:
/// only its own load's, and only back to the last message of any other sort, so nothing
/// else is dropped or reordered. A Stopped obsoletes all of it. A Progress obsoletes the
/// one with the same pause state, so at most two wait: the newest, and the other side of
/// the last pause or resume.
fn enqueue(pending: &mut VecDeque<Queued>, next: Queued) {
    if let Queued::Report {
        report,
        play_session_id,
        paused,
        ..
    } = &next
    {
        let run = pending
            .iter()
            .rev()
            .take_while(|queued| queued.progress_of(play_session_id).is_some())
            .count();
        let earlier = pending.split_off(pending.len() - run);
        pending.extend(earlier.into_iter().filter(|queued| {
            matches!(report, Report::Progress)
                && queued.progress_of(play_session_id) != Some(*paused)
        }));
    }
    pending.push_back(next);
}

/// Sends queued messages one at a time until every sender is gone and nothing waits.
async fn drain(api: Api, mut rx: UnboundedReceiver<Queued>) {
    let mut pending = VecDeque::new();
    loop {
        let queued = match pending.pop_front() {
            Some(queued) => queued,
            None => match rx.next().await {
                Some(queued) => queued,
                None => break,
            },
        };
        let mut sending = pin!(queued.send(&api).fuse());
        // keep taking messages while the request is in flight, so a slow server
        // leaves no backlog of obsolete positions
        let sent = loop {
            futures::select_biased! {
                arrived = rx.next() => if let Some(arrived) = arrived {
                    enqueue(&mut pending, arrived);
                },
                sent = sending => break sent,
            }
        };
        if let Err(err) = sent {
            crate::log::write(&format!("playback report failed: {err}"));
        }
    }
}

/// The playback report queue. A signed-in session has exactly one, so what an earlier
/// load or Player queued reaches the server before what a later one queues, and is
/// still sent after that Player is gone.
#[derive(Clone)]
pub struct Reporter(UnboundedSender<Queued>);

impl Reporter {
    pub fn new(api: Api, cx: &App) -> Self {
        let (tx, rx) = mpsc::unbounded();
        // background: keeps sending while quit blocks the main thread
        cx.background_spawn(drain(api, rx)).detach();
        Self(tx)
    }

    pub(super) fn send(&self, queued: Queued) {
        // the receiver lives as long as any sender
        let _ = self.0.unbounded_send(queued);
    }

    /// Resolves once everything queued so far has been sent or has failed.
    pub fn flush(&self) -> impl Future<Output = ()> + use<> {
        let (done, flushed) = oneshot::channel();
        self.send(Queued::Flushed(done));
        async move {
            // cancelled only if the queue is gone, leaving nothing to wait for
            let _ = flushed.await;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::sync::Arc;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use futures::channel::{mpsc, oneshot};

    use super::{Queued, drain, enqueue};
    use crate::jellyfin::tests::{Request, api_for, scripted_server};
    use crate::jellyfin::{PlaybackItem, Report};

    fn item(id: &str, transcode: Option<&str>) -> Arc<PlaybackItem> {
        let mut item: PlaybackItem =
            serde_json::from_value(serde_json::json!({ "Id": id })).unwrap();
        item.stream.transcode = transcode.map(Into::into);
        Arc::new(item)
    }

    fn report(report: Report, session: &str, seconds: f64, paused: bool) -> Queued {
        Queued::Report {
            report,
            item: item(session, None),
            play_session_id: session.into(),
            seconds,
            paused,
        }
    }

    /// Compact form of what waits, for comparing whole queues.
    fn shape(pending: &VecDeque<Queued>) -> Vec<String> {
        pending
            .iter()
            .map(|queued| match queued {
                Queued::Report {
                    report,
                    play_session_id,
                    seconds,
                    paused,
                    ..
                } => {
                    let kind = match report {
                        Report::Start => "start",
                        Report::Progress => "progress",
                        Report::Stopped => "stopped",
                    };
                    let paused = if *paused { " paused" } else { "" };
                    format!("{play_session_id} {kind} {seconds}{paused}")
                }
                Queued::Played(item) => format!("{} played", item.id),
                Queued::ReleaseEncoder(session) => format!("{session} release"),
                Queued::Flushed(_) => "flush".into(),
            })
            .collect()
    }

    #[test]
    fn only_superseded_progress_of_the_same_load_is_dropped() {
        use Report::{Progress, Start, Stopped};
        let mut pending = VecDeque::new();
        for queued in [
            report(Start, "a", 0., false),
            report(Progress, "a", 10., false),
            report(Progress, "a", 11., true),
            report(Progress, "a", 12., false),
            report(Progress, "a", 13., true),
        ] {
            enqueue(&mut pending, queued);
        }
        // one per pause state, newest last
        assert_eq!(
            shape(&pending),
            ["a start 0", "a progress 12", "a progress 13 paused"]
        );

        // Stopped supersedes what still waits for its load, and nothing across loads
        for queued in [
            report(Stopped, "a", 14., false),
            Queued::Played(item("a", None)),
            report(Start, "b", 0., false),
            report(Progress, "b", 1., false),
            report(Progress, "a", 15., false),
            report(Progress, "b", 2., false),
        ] {
            enqueue(&mut pending, queued);
        }
        assert_eq!(
            shape(&pending),
            [
                "a start 0",
                "a stopped 14",
                "a played",
                "b start 0",
                "b progress 1",
                "a progress 15",
                "b progress 2",
            ]
        );
    }

    #[test]
    fn a_slow_failing_server_keeps_load_order_and_strands_nothing() {
        let (seen_tx, seen) = channel::<Request>();
        let (release, held) = channel::<()>();
        let server = scripted_server(move |request| {
            let first = request.target == "/Sessions/Playing" && request.json()["ItemId"] == "a";
            // the old load's Stopped and the watched request both fail
            let fails = request.target.ends_with("/Stopped") || request.target.contains("Played");
            seen_tx.send(request.clone()).unwrap();
            if first {
                held.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            (if fails { 500 } else { 204 }, String::new())
        });
        let (api, _expired) = api_for(&server);
        let (tx, rx) = mpsc::unbounded();
        let sender = std::thread::spawn(move || futures::executor::block_on(drain(api, rx)));
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();

        tx.unbounded_send(report(Report::Start, "a", 0., false))
            .unwrap();
        assert_eq!(next().target, "/Sessions/Playing");
        // everything below waits behind the held Start
        for queued in [
            report(Report::Progress, "a", 1., false),
            report(Report::Progress, "a", 2., false),
            report(Report::Stopped, "a", 3., false),
            Queued::Played(item("a", None)),
            Queued::ReleaseEncoder("cancelled".into()),
            report(Report::Start, "b", 0., false),
            report(Report::Progress, "b", 4., false),
            report(Report::Progress, "b", 5., false),
        ] {
            tx.unbounded_send(queued).unwrap();
        }
        let (done, flushed) = oneshot::channel();
        tx.unbounded_send(Queued::Flushed(done)).unwrap();
        drop(tx);
        assert!(
            seen.recv_timeout(Duration::from_millis(300)).is_err(),
            "one request in flight at a time"
        );
        release.send(()).unwrap();

        futures::executor::block_on(flushed).unwrap();
        sender.join().unwrap();
        let order: Vec<_> = seen
            .try_iter()
            .map(|request| {
                let body = request.json();
                let seconds = body["PositionTicks"].as_i64().map(|t| t / 10_000_000);
                (request.method, request.target, seconds)
            })
            .collect();
        let line = |method: &str, target: &str, seconds| (method.into(), target.into(), seconds);
        assert_eq!(
            order,
            [
                line("POST", "/Sessions/Playing/Stopped", Some(3)),
                line("POST", "/Users/user/PlayedItems/a", None),
                line(
                    "DELETE",
                    "/Videos/ActiveEncodings?deviceId=device&playSessionId=cancelled",
                    None
                ),
                line("POST", "/Sessions/Playing", Some(0)),
                line("POST", "/Sessions/Playing/Progress", Some(5)),
            ]
        );
    }
}
