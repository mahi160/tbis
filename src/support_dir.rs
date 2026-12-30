//! Per-user data shared by session/settings, fonts, shaders and mpv configuration.
//! App bundles use `tbis`; unbundled runs (including `cargo run --release`) use
//! `tbis-dev`, so development never reads or overwrites the installed app's data. A
//! beta build uses `tbis-beta` (`update::BETA`).

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How long a launch waits for an exiting instance: Windows' update relaunch starts the
/// new process before the old one has quit.
const HANDOVER: Duration = Duration::from_secs(5);
const HANDOVER_POLL: Duration = Duration::from_millis(100);

/// Makes this process the only one using the data folder while the returned file stays
/// open; `None` when another instance holds it. Every instance saves its whole config, so
/// a second one could restore a signed-out session or replace a newer account's.
/// The OS releases the lock when its owner exits or crashes, so the file is never removed.
pub fn claim() -> io::Result<Option<File>> {
    claim_at(&app_support_dir(), HANDOVER)
}

fn claim_at(dir: &Path, wait: Duration) -> io::Result<Option<File>> {
    fs::create_dir_all(dir)?;
    let file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("instance.lock"))?;
    let deadline = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if Instant::now() < deadline => {
                std::thread::sleep(HANDOVER_POLL);
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(err)) => return Err(err),
        }
    }
}

pub fn app_support_dir() -> PathBuf {
    dirs::data_dir()
        .expect("no per-user data directory")
        .join(folder_name())
}

/// Where fetched artwork is kept; the OS may empty it.
pub fn artwork_dir() -> PathBuf {
    dirs::cache_dir()
        .expect("no per-user cache directory")
        .join(folder_name())
        .join("artwork")
}

fn folder_name() -> &'static str {
    if crate::update::BETA {
        "tbis-beta"
    } else if crate::update::installed().is_some() || system_package() {
        "tbis"
    } else {
        "tbis-dev"
    }
}

/// Installed by the Linux package, which has no self-update to tell by.
fn system_package() -> bool {
    cfg!(target_os = "linux") && std::env::current_exe().is_ok_and(|exe| exe.starts_with("/usr"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_owner_holds_the_data_folder() {
        let dir = std::env::temp_dir().join(format!("tbis-lock-test-{}", uuid::Uuid::new_v4()));
        let first = claim_at(&dir, Duration::ZERO).unwrap();
        assert!(first.is_some());
        assert!(claim_at(&dir, Duration::ZERO).unwrap().is_none());

        // a launch waits for an exiting instance (Windows update relaunch)
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            drop(first);
        });
        let second = claim_at(&dir, HANDOVER).unwrap();
        release.join().unwrap();
        assert!(second.is_some());

        // the file a dead instance leaves behind does not block the next launch
        drop(second);
        assert!(dir.join("instance.lock").exists());
        assert!(claim_at(&dir, Duration::ZERO).unwrap().is_some());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cargo_runs_use_separate_data() {
        assert_eq!(
            app_support_dir(),
            dirs::data_dir().unwrap().join("tbis-dev")
        );
    }
}
