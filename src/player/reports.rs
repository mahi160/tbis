//! Server reports: what the Player queues, and the one task that sends it in order.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::pin;
use std::sync::Arc;

use futures::channel::{
    mpsc::{self, UnboundedSender},
    oneshot,
};
use futures::{FutureExt as _, StreamExt as _};
use gpui_kit::*;

use crate::jellyfin::{Api, PlaybackItem, Report};

/// How long after teardown a never-started encoder is deleted again.
const LATE_ENCODER: std::time::Duration = std::time::Duration::from_millis(500);
/// Server update queued by the Player; sent in order, even after it closes.
pub(super) enum Queued {
    Report {
        report: Report,
        item: Arc<PlaybackItem>,
        seconds: f64,
        paused: bool,
    },
    /// `wait` bounds how long mpv may take to stop reading.
    Teardown(Teardown, std::time::Duration),
    /// Answered once no teardown of this item waits to be sent; see [`after_stop`].
    AfterStop(String, oneshot::Sender<()>),
    /// Answered once everything queued before it has been sent.
    Flushed(oneshot::Sender<()>),
}

/// What the server still needs once mpv lets go of a stream: Stopped (or, never
/// started, just the encoder deleted), and Played when it finished.
pub(super) struct Teardown {
    pub(super) item: Arc<PlaybackItem>,
    /// A server route's file end: the encoder is deleted only once mpv stops reading,
    /// else its next request restarts it.
    pub(super) ended: Option<oneshot::Receiver<()>>,
    /// Position and pause state for Stopped; `None`: playback never started.
    pub(super) stopped: Option<(f64, bool)>,
    pub(super) played: bool,
}

impl Teardown {
    /// For a stream mpv never opened.
    pub(super) fn unopened(item: Arc<PlaybackItem>) -> Self {
        Self {
            item,
            ended: None,
            stopped: None,
            played: false,
        }
    }

    /// `wait` bounds how long mpv may take to stop reading; `sleep` is the timer.
    async fn run<F: Future<Output = ()>>(
        self,
        api: &Api,
        sleep: &impl Fn(std::time::Duration) -> F,
        wait: std::time::Duration,
    ) -> anyhow::Result<()> {
        if let Some(ended) = self.ended {
            let _ = futures::future::select(ended, Box::pin(sleep(wait))).await;
        }
        let result = match self.stopped {
            Some((seconds, paused)) => {
                api.report(Report::Stopped, &self.item, seconds, paused)
                    .await
            }
            None if self.item.stream.route.has_encoder() => {
                let _ = api.stop_encoder(&self.item).await;
                // Jellyfin may register a job for a request it accepted before teardown.
                sleep(LATE_ENCODER).await;
                api.stop_encoder(&self.item).await
            }
            None => Ok(()),
        };
        // explicit: Stopped near end alone depends on server's resume thresholds
        if self.played {
            return result.and(api.set_played(&self.item.id, true).await);
        }
        result
    }
}

impl Queued {
    async fn send<F: Future<Output = ()>>(
        self,
        api: &Api,
        sleep: &impl Fn(std::time::Duration) -> F,
    ) -> anyhow::Result<()> {
        match self {
            Self::Report {
                report,
                item,
                seconds,
                paused,
            } => api.report(report, &item, seconds, paused).await,
            Self::Teardown(teardown, wait) => teardown.run(api, sleep, wait).await,
            Self::Flushed(done) | Self::AfterStop(_, done) => {
                let _ = done.send(());
                Ok(())
            }
        }
    }

    /// The item whose load this ends.
    fn tears_down(&self) -> Option<&str> {
        match self {
            Self::Teardown(teardown, _) => Some(&teardown.item.id),
            _ => None,
        }
    }

    /// The pause state, if this is a Progress report for `session`.
    fn progress_of(&self, session: &str) -> Option<bool> {
        match self {
            Self::Report {
                report: Report::Progress,
                item,
                paused,
                ..
            } if item.stream.session_id == session => Some(*paused),
            _ => None,
        }
    }
}

/// Resolves once the position of every closed load of `item_id` has been sent, so a read
/// made then sees it.
pub(super) fn after_stop(
    reports: &UnboundedSender<Queued>,
    item_id: &str,
) -> impl Future<Output = ()> + use<> {
    let (done, sent) = oneshot::channel();
    let _ = reports.unbounded_send(Queued::AfterStop(item_id.to_owned(), done));
    async move {
        let _ = sent.await;
    }
}

/// Adds `next` to the waiting messages, first dropping the Progress it makes obsolete:
/// only its own stream's, and only back to the last message of any other sort, so
/// nothing else is dropped or reordered. A Stopped or a teardown obsoletes all of it. A
/// Progress obsoletes the one with the same pause state, so at most two wait: the
/// newest, and the other side of the last pause or resume.
fn enqueue(pending: &mut VecDeque<Queued>, next: Queued) {
    let (item, keeps) = match &next {
        Queued::Report {
            report,
            item,
            paused,
            ..
        } => (item, matches!(report, Report::Progress).then_some(!*paused)),
        Queued::Teardown(teardown, _) => (&teardown.item, None),
        Queued::Flushed(_) | Queued::AfterStop(..) => {
            pending.push_back(next);
            return;
        }
    };
    let session = item.stream.session_id.as_str();
    let run = pending
        .iter()
        .rev()
        .take_while(|queued| queued.progress_of(session).is_some())
        .count();
    let earlier = pending.split_off(pending.len() - run);
    pending.extend(
        earlier
            .into_iter()
            .filter(|queued| keeps.is_some() && queued.progress_of(session) == keeps),
    );
    pending.push_back(next);
}

/// Sends queued messages one at a time until every sender is gone and nothing waits.
async fn drain<F: Future<Output = ()>>(
    api: Api,
    sleep: impl Fn(std::time::Duration) -> F,
    mut rx: mpsc::UnboundedReceiver<Queued>,
) {
    let mut pending = VecDeque::new();
    loop {
        let queued = match pending.pop_front() {
            Some(queued) => queued,
            None => match rx.next().await {
                Some(queued) => queued,
                None => break,
            },
        };
        let ending = queued.tears_down().map(str::to_owned);
        let mut sending = pin!(queued.send(&api, &sleep).fuse());
        // keep taking messages while the request is in flight, so a slow server
        // leaves no backlog of obsolete positions
        let sent = loop {
            futures::select_biased! {
                arrived = rx.next() => match arrived {
                    // nothing of this item's to wait for: not behind other items' reports
                    Some(Queued::AfterStop(id, done))
                        if ending.as_deref() != Some(&id)
                            && !pending.iter().any(|q| q.tears_down() == Some(&id)) =>
                    {
                        let _ = done.send(());
                    }
                    Some(arrived) => enqueue(&mut pending, arrived),
                    None => {}
                },
                sent = sending => break sent,
            }
        };
        if let Err(err) = sent {
            crate::log::write(&format!("playback report failed: {err}"));
        }
    }
}

/// The one report queue, so the server sees every Player's reports in order, and quit
/// can wait for the ones an earlier close left behind.
#[derive(Clone)]
pub struct Reporter(UnboundedSender<Queued>);

impl Reporter {
    pub fn new(api: Api, cx: &App) -> Self {
        let (tx, rx) = mpsc::unbounded::<Queued>();
        let executor = cx.background_executor().clone();
        let sleep = move |wait| executor.timer(wait);
        cx.background_executor()
            .spawn(drain(api, sleep, rx))
            .detach();
        Self(tx)
    }

    pub(super) fn sender(&self) -> UnboundedSender<Queued> {
        self.0.clone()
    }

    /// Resolves once everything queued so far has been sent.
    pub fn flush(&self) -> impl Future<Output = ()> + use<> {
        let (done, flushed) = oneshot::channel();
        let _ = self.0.unbounded_send(Queued::Flushed(done));
        async move {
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

    use futures::FutureExt as _;

    use super::{Queued, Teardown, after_stop, drain, enqueue};
    use crate::jellyfin::tests::{Request, api_for, scripted_server};
    use crate::jellyfin::{Conversion, PlaybackItem, Report, Route};

    fn item(session: &str) -> Arc<PlaybackItem> {
        let mut item: PlaybackItem =
            serde_json::from_value(serde_json::json!({ "Id": session })).unwrap();
        item.stream.session_id = session.into();
        Arc::new(item)
    }

    fn report(report: Report, session: &str, seconds: f64, paused: bool) -> Queued {
        Queued::Report {
            report,
            item: item(session),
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
                    item,
                    seconds,
                    paused,
                } => {
                    let kind = match report {
                        Report::Start => "start",
                        Report::Progress => "progress",
                        Report::Stopped => "stopped",
                    };
                    let paused = if *paused { " paused" } else { "" };
                    format!("{} {kind} {seconds}{paused}", item.id)
                }
                Queued::Teardown(teardown, _) => format!("{} teardown", teardown.item.id),
                Queued::Flushed(_) | Queued::AfterStop(..) => "flush".into(),
            })
            .collect()
    }

    #[test]
    fn only_superseded_progress_of_the_same_stream_is_dropped() {
        use Report::{Progress, Start};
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

        // a teardown supersedes what still waits for its stream, and nothing across streams
        for queued in [
            Queued::Teardown(Teardown::unopened(item("a")), Duration::ZERO),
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
                "a teardown",
                "b start 0",
                "b progress 1",
                "a progress 15",
                "b progress 2",
            ]
        );
    }

    #[test]
    fn a_read_waits_for_that_items_stop_and_no_other() {
        let (seen_tx, seen) = channel::<Request>();
        let (release, held) = channel::<()>();
        let server = scripted_server(move |request| {
            seen_tx.send(request.clone()).unwrap();
            held.recv_timeout(Duration::from_secs(5)).unwrap();
            (204, String::new())
        });
        let (api, _expired) = api_for(&server);
        let (tx, rx) = mpsc::unbounded();
        let no_wait = |_| futures::future::ready(());
        let sender =
            std::thread::spawn(move || futures::executor::block_on(drain(api, no_wait, rx)));
        let stop = |id: &str| {
            let teardown = Teardown {
                item: item(id),
                ended: None,
                stopped: Some((120., false)),
                played: false,
            };
            Queued::Teardown(teardown, Duration::ZERO)
        };
        tx.unbounded_send(stop("a")).unwrap();
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();
        next();

        // `a`'s is in flight and `c`'s waits behind it
        tx.unbounded_send(stop("c")).unwrap();
        let mut in_flight = after_stop(&tx, "a").boxed();
        let mut waiting = after_stop(&tx, "c").boxed();
        futures::executor::block_on(after_stop(&tx, "b"));
        assert!((&mut in_flight).now_or_never().is_none());
        assert!((&mut waiting).now_or_never().is_none());

        release.send(()).unwrap();
        release.send(()).unwrap();
        futures::executor::block_on(in_flight);
        futures::executor::block_on(waiting);
        drop(tx);
        sender.join().unwrap();
    }

    #[test]
    fn a_load_owes_stopped_or_its_encoder_and_watched_only_when_finished() {
        let (seen_tx, seen) = channel::<Request>();
        let server = scripted_server(move |request| {
            seen_tx.send(request.clone()).unwrap();
            (204, String::new())
        });
        let (api, _expired) = api_for(&server);
        let no_wait = |_| futures::future::ready(());
        let sent = |route: Route, stopped: Option<(f64, bool)>, played: bool| {
            let mut load = item("a");
            Arc::get_mut(&mut load).unwrap().stream.route = route;
            let teardown = Teardown {
                item: load,
                ended: None,
                stopped,
                played,
            };
            futures::executor::block_on(teardown.run(&api, &no_wait, Duration::ZERO)).unwrap();
            seen.try_iter()
                .map(|request| {
                    let target = request.target.split('?').next().unwrap_or_default();
                    format!("{} {target}", request.method)
                })
                .collect::<Vec<_>>()
        };
        let server_route = Route::Server(Conversion::Video);
        let (stopped, release) = (
            "POST /Sessions/Playing/Stopped",
            "DELETE /Videos/ActiveEncodings",
        );

        // never started: no made-up report, but the server's job is released, twice
        // in case it registered one late
        assert!(sent(Route::DirectPlay, None, false).is_empty());
        assert_eq!(sent(server_route, None, false), [release, release]);
        // started: Stopped, which also ends the job
        assert_eq!(sent(Route::DirectPlay, Some((1., false)), false), [stopped]);
        let mut ended = sent(server_route, Some((1., false)), false);
        ended.sort();
        assert_eq!(ended, [release, stopped]);
        // finished: also marked watched
        assert_eq!(
            sent(Route::DirectPlay, Some((1., false)), true),
            [stopped, "POST /Users/user/PlayedItems/a"]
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
        let no_wait = |_| futures::future::ready(());
        let sender =
            std::thread::spawn(move || futures::executor::block_on(drain(api, no_wait, rx)));
        let next = || seen.recv_timeout(Duration::from_secs(5)).unwrap();

        tx.unbounded_send(report(Report::Start, "a", 0., false))
            .unwrap();
        assert_eq!(next().target, "/Sessions/Playing");
        let finished = Teardown {
            item: item("a"),
            ended: None,
            stopped: Some((3., false)),
            played: true,
        };
        let mut cancelled = item("cancelled");
        Arc::get_mut(&mut cancelled).unwrap().stream.route = Route::Server(Conversion::Video);
        // everything below waits behind the held Start
        for queued in [
            report(Report::Progress, "a", 1., false),
            report(Report::Progress, "a", 2., false),
            Queued::Teardown(finished, Duration::ZERO),
            Queued::Teardown(Teardown::unopened(cancelled), Duration::ZERO),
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
                format!("{} {} {seconds:?}", request.method, request.target)
            })
            .collect();
        let release_encoder =
            "DELETE /Videos/ActiveEncodings?deviceId=device&playSessionId=cancelled None";
        assert_eq!(
            order,
            [
                "POST /Sessions/Playing/Stopped Some(3)",
                "POST /Users/user/PlayedItems/a None",
                release_encoder,
                release_encoder,
                "POST /Sessions/Playing Some(0)",
                "POST /Sessions/Playing/Progress Some(5)",
            ]
        );
    }
}
