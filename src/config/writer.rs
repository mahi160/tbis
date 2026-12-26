//! The thread that writes the configuration.

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use futures::FutureExt as _;
use futures::channel::mpsc::{UnboundedReceiver, unbounded};
use futures::channel::oneshot;

use super::{Config, path, save_to};

/// How long login, logout and quit wait for the configuration to reach disk.
pub const BARRIER: Duration = Duration::from_secs(5);

/// How an ordinary save ended.
pub type Saved = Result<(), io::ErrorKind>;

struct Job {
    config: Box<Config>,
    what: &'static str,
    /// Set by a barrier, whose caller is waiting for this very write.
    done: Option<Box<dyn FnOnce(io::Result<()>) + Send>>,
}

fn stopped() -> io::Error {
    io::Error::other("the configuration writer stopped")
}

/// A barrier's result, given up on when `timeout` ends first.
pub async fn within(
    barrier: impl Future<Output = io::Result<()>>,
    timeout: impl Future<Output = ()>,
) -> io::Result<()> {
    let mut barrier = std::pin::pin!(barrier.fuse());
    let mut timeout = std::pin::pin!(timeout.fuse());
    futures::select_biased! {
        result = barrier => result,
        () = timeout => Err(io::ErrorKind::TimedOut.into()),
    }
}

/// The one thread that writes the configuration. Snapshots reach disk in the order they
/// were given, so an older one can't undo a newer one, and an ordinary one a newer one
/// has already replaced is skipped. Dropping it lets the thread finish and exit.
pub struct Writer {
    jobs: mpsc::Sender<Job>,
}

impl Writer {
    /// The writer of the user's configuration, and how each ordinary save ended.
    pub fn new() -> (Self, UnboundedReceiver<Saved>) {
        let path = path();
        Self::writing(move |config| save_to(config, &path))
    }

    pub(crate) fn writing(
        mut write: impl FnMut(&Config) -> io::Result<()> + Send + 'static,
    ) -> (Self, UnboundedReceiver<Saved>) {
        let (jobs, queue) = mpsc::channel::<Job>();
        let (saved, results) = unbounded();
        // should the thread not start, every save reports the closed channel
        let thread = std::thread::Builder::new().name("config-writer".into());
        let started = thread.spawn(move || {
            while let Ok(mut job) = queue.recv() {
                while job.done.is_none() {
                    let Ok(newer) = queue.try_recv() else { break };
                    job = newer;
                }
                let result = write(&job.config);
                if let Err(err) = &result {
                    // the kind only: an error can quote the configuration
                    crate::log::write(&format!("failed to save {}: {}", job.what, err.kind()));
                }
                match job.done {
                    Some(done) => done(result),
                    None => drop(saved.unbounded_send(result.map_err(|err| err.kind()))),
                }
            }
        });
        if let Err(err) = started {
            crate::log::write(&format!(
                "failed to start the config writer: {}",
                err.kind()
            ));
        }
        (Self { jobs }, results)
    }

    /// Queues an ordinary change; the result arrives on the receiver.
    pub fn save(&self, config: &Config, what: &'static str) {
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: None,
        };
        // only fails without a thread, which the next barrier reports
        drop(self.jobs.send(job));
    }

    /// Writes `config` after everything queued; the future is that write's result. The
    /// write happens whether or not anyone waits for it.
    pub fn barrier(
        &self,
        config: &Config,
        what: &'static str,
    ) -> impl Future<Output = io::Result<()>> + use<> {
        let (done, result) = oneshot::channel();
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: Some(Box::new(move |saved| drop(done.send(saved)))),
        };
        let queued = self.jobs.send(job).is_ok();
        async move {
            if !queued {
                return Err(stopped());
            }
            result.await.unwrap_or_else(|_| Err(stopped()))
        }
    }

    /// `barrier`, waited for on this thread, up to `BARRIER`: for quit.
    pub fn save_now(&self, config: &Config, what: &'static str) -> io::Result<()> {
        self.save_within(config, what, BARRIER)
    }

    fn save_within(&self, config: &Config, what: &'static str, wait: Duration) -> io::Result<()> {
        let (done, result) = mpsc::channel();
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: Some(Box::new(move |saved| drop(done.send(saved)))),
        };
        self.jobs.send(job).map_err(|_| stopped())?;
        match result.recv_timeout(wait) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(stopped()),
        }
    }

    /// Drops the session and its recent searches, in memory at once and then on disk. A
    /// failed write leaves the saved session: see [`logout_failed`].
    pub fn forget_session(
        &self,
        config: &mut Config,
    ) -> impl Future<Output = io::Result<()>> + use<> {
        config.session = None;
        config.recent_searches.clear();
        self.barrier(config, "logout")
    }
}

/// The user's words for a logout that did not reach the disk.
pub fn logout_failed(err: &io::Error) -> String {
    format!("Logout is not durably complete: the saved session may remain on disk ({err}).")
}

#[cfg(test)]
mod tests {
    use super::Writer;
    use crate::config::tests::signed_in;
    use std::sync::mpsc;
    use std::time::Duration;

    /// A writer whose disk waits for a release per write, and the volumes and sessions
    /// it wrote.
    fn gated_writer() -> (Writer, mpsc::Receiver<(f64, bool)>, mpsc::Sender<()>) {
        let (wrote, written) = mpsc::channel();
        let (release, gate) = mpsc::channel::<()>();
        let (writer, _) = Writer::writing(move |config| {
            wrote
                .send((config.volume, config.session.is_some()))
                .unwrap();
            gate.recv().map_err(std::io::Error::other)
        });
        (writer, written, release)
    }

    #[test]
    fn a_slow_disk_skips_replaced_saves_and_never_restores_a_session() {
        let (writer, written, release) = gated_writer();
        let mut config = signed_in();
        config.volume = 1.;
        writer.save(&config, "test");
        // the first write is now stuck on the disk
        assert_eq!(written.recv().unwrap(), (1., true));
        for volume in [2., 3.] {
            config.volume = volume;
            writer.save(&config, "test");
        }
        for _ in 0..3 {
            release.send(()).unwrap();
        }
        futures::executor::block_on(writer.forget_session(&mut config)).unwrap();
        // 2 is never written, 3 only if the disk got to it before the logout did, and
        // nothing follows the logout
        let writes: Vec<_> = written.try_iter().collect();
        assert!(
            matches!(writes[..], [(3., false)] | [(3., true), (3., false)]),
            "{writes:?}"
        );
    }

    #[test]
    fn a_barrier_gives_up_on_a_stuck_disk() {
        let (writer, _written, _release) = gated_writer();
        let err = writer
            .save_within(&signed_in(), "test", Duration::from_millis(20))
            .unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::TimedOut);
    }
}
