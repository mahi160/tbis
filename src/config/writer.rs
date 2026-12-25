//! The thread that writes the configuration.

use std::io;
use std::sync::mpsc;
use std::time::Duration;

use futures::channel::mpsc::{UnboundedReceiver, unbounded};

use super::{Config, path, save_to};

/// How long login, logout and quit wait for the configuration to reach disk.
const BARRIER: Duration = Duration::from_secs(5);

/// How an ordinary save ended.
pub type Saved = Result<(), io::ErrorKind>;

struct Job {
    config: Box<Config>,
    what: &'static str,
    /// Set by a barrier, whose caller is waiting for this very write.
    done: Option<mpsc::Sender<io::Result<()>>>,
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

    pub(super) fn writing(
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
                    Some(done) => drop(done.send(result)),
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

    /// Writes `config` after everything queued and waits for it, up to `BARRIER`.
    pub fn save_now(&self, config: &Config, what: &'static str) -> io::Result<()> {
        self.save_within(config, what, BARRIER)
    }

    fn save_within(&self, config: &Config, what: &'static str, wait: Duration) -> io::Result<()> {
        let (done, result) = mpsc::channel();
        let job = Job {
            config: Box::new(config.clone()),
            what,
            done: Some(done),
        };
        let stopped = || io::Error::other("the configuration writer stopped");
        self.jobs.send(job).map_err(|_| stopped())?;
        match result.recv_timeout(wait) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => Err(io::ErrorKind::TimedOut.into()),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err(stopped()),
        }
    }

    /// Drops the session and its recent searches in memory and on disk. `Err` is the
    /// user-facing reason logout is not durably complete: the saved session may remain
    /// on disk.
    pub fn forget_session(&self, config: &mut Config) -> Result<(), String> {
        config.session = None;
        config.recent_searches.clear();
        self.save_now(config, "logout").map_err(|err| {
            format!("Logout is not durably complete: the saved session may remain on disk ({err}).")
        })
    }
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
        writer.forget_session(&mut config).unwrap();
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
