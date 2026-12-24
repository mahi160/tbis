use std::ffi::{CString, OsStr};
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context as _, Result, anyhow, ensure};

use crate::update::Installed;

/// The running `…/tbis.app`.
struct Bundle(PathBuf);

/// Staging folders sit beside the app as `.tbis-update-<uuid>`.
const STAGING_PREFIX: &str = ".tbis-update-";

/// `…/tbis.app` when running from one; `None` for `cargo run`.
pub(super) fn bundle_path() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let bundle = exe.parent()?.parent()?.parent()?;
    (bundle.extension()? == "app").then(|| bundle.to_path_buf())
}

pub fn installed() -> Option<Box<dyn Installed>> {
    bundle_path().map(|bundle| Box::new(Bundle(bundle)) as _)
}

/// Removes staging folders an earlier update left beside `bundle` (it crashed or was
/// killed mid-update), except one holding the only backup of the app, which versions
/// that moved the app aside before replacing it could leave.
pub(super) fn clean_up_stale_staging(bundle: &Path) {
    let Some(parent) = bundle.parent() else {
        return;
    };
    let entries = match std::fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(err) => {
            crate::log::write(&format!("update cleanup {}: {err}", parent.display()));
            return;
        }
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with(STAGING_PREFIX) {
            cleanup_staging(&entry.path());
        }
    }
}

impl Installed for Bundle {
    fn asset_suffix(&self) -> &'static str {
        "-macos-arm64.zip"
    }

    /// Unzips `zip` beside the app, checks its signature, then swaps it in for the running
    /// app. The old app is only replaced once the new one is fully in place and verified.
    fn install(&self, zip: &[u8]) -> Result<()> {
        let bundle = &self.0;
        let parent = bundle.parent().context("app has no parent folder")?;
        let staging = create_staging(parent)?;
        let result = swap_in(bundle, &staging, zip);
        cleanup_staging(&staging);
        result
    }

    /// Reopens the app once this process has exited.
    fn relaunch(&self) -> Result<()> {
        Command::new("/bin/sh")
            .args([
                "-c",
                r#"while kill -0 "$0" 2>/dev/null; do sleep 0.2; done; open "$1""#,
            ])
            .arg(std::process::id().to_string())
            .arg(&self.0)
            .spawn()?;
        Ok(())
    }
}

fn create_staging(parent: &Path) -> Result<PathBuf> {
    let staging = parent.join(format!("{STAGING_PREFIX}{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&staging)
        .with_context(|| format!("can't write to {}", parent.display()))?;
    Ok(staging)
}

/// Removes `staging` unless it holds `old.app`, an older version's only backup of the app.
fn cleanup_staging(staging: &Path) {
    if matches!(staging.join("old.app").try_exists(), Ok(false))
        && let Err(err) = std::fs::remove_dir_all(staging)
    {
        crate::log::write(&format!("update cleanup {}: {err}", staging.display()));
    }
}

fn swap_in(bundle: &Path, staging: &Path, zip: &[u8]) -> Result<()> {
    let zip_path = staging.join("tbis.zip");
    std::fs::write(&zip_path, zip)?;
    let extract = [
        OsStr::new("-x"),
        OsStr::new("-k"),
        zip_path.as_os_str(),
        staging.as_os_str(),
    ];
    run("ditto", &extract)?;
    let new = staging.join("tbis.app");
    let verify = [
        OsStr::new("--verify"),
        OsStr::new("--deep"),
        OsStr::new("--strict"),
        new.as_os_str(),
    ];
    run("codesign", &verify).context("downloaded app failed its signature check")?;

    replace_bundle(bundle, staging, swap)
}

/// Exchanges the downloaded app and the installed one in a single step, so an
/// interruption leaves a whole app in place. The old one ends up in `staging`.
fn replace_bundle(
    bundle: &Path,
    staging: &Path,
    swap: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<()> {
    swap(&staging.join("tbis.app"), bundle).map_err(|err| {
        // only some filesystems can swap; anything less risks leaving no app at all
        let hint = match err.raw_os_error() {
            Some(libc::ENOTSUP) => " (this disk can't; download the new version instead)",
            _ => "",
        };
        anyhow!("can't swap the new app into place{hint}: {err}")
    })
}

fn swap(a: &Path, b: &Path) -> io::Result<()> {
    let c_path = |path: &Path| CString::new(path.as_os_str().as_bytes());
    let (a, b) = (c_path(a)?, c_path(b)?);
    // SAFETY: both are NUL-terminated paths that outlive the call
    match unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

fn run(program: &str, args: &[&OsStr]) -> Result<String> {
    let output = Command::new(program).args(args).output()?;
    ensure!(
        output.status.success(),
        "{program} failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    );
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use super::{clean_up_stale_staging, cleanup_staging, create_staging, replace_bundle, swap};
    use std::fs;
    use std::io;
    use std::path::{Path, PathBuf};

    struct Bundles {
        root: PathBuf,
        bundle: PathBuf,
        staging: PathBuf,
    }

    impl Bundles {
        fn new() -> Self {
            let root =
                std::env::temp_dir().join(format!("tbis-update-test-{}", uuid::Uuid::new_v4()));
            fs::create_dir(&root).unwrap();
            let bundle = root.join("tbis.app");
            fs::create_dir(&bundle).unwrap();
            fs::write(bundle.join("version"), "old").unwrap();
            let staging = create_staging(&root).unwrap();
            let new = staging.join("tbis.app");
            fs::create_dir(&new).unwrap();
            fs::write(new.join("version"), "new").unwrap();
            Self {
                root,
                bundle,
                staging,
            }
        }
    }

    impl Drop for Bundles {
        fn drop(&mut self) {
            fs::remove_dir_all(&self.root).unwrap();
        }
    }

    fn version_at(bundle: &Path) -> String {
        fs::read_to_string(bundle.join("version")).unwrap()
    }

    #[test]
    fn replacement_swaps_the_apps_and_cleans_staging() {
        let bundles = Bundles::new();
        replace_bundle(&bundles.bundle, &bundles.staging, swap).unwrap();
        // both apps stay whole until the staging goes
        assert_eq!(version_at(&bundles.bundle), "new");
        assert_eq!(version_at(&bundles.staging.join("tbis.app")), "old");
        cleanup_staging(&bundles.staging);
        assert!(!bundles.staging.exists());
    }

    #[test]
    fn an_interruption_after_the_swap_is_cleared_at_the_next_start() {
        let bundles = Bundles::new();
        replace_bundle(&bundles.bundle, &bundles.staging, swap).unwrap();
        clean_up_stale_staging(&bundles.bundle);
        assert_eq!(version_at(&bundles.bundle), "new");
        assert!(!bundles.staging.exists());
    }

    #[test]
    fn a_failed_swap_leaves_the_current_app() {
        for code in [libc::EACCES, libc::ENOTSUP] {
            let bundles = Bundles::new();
            let err = replace_bundle(&bundles.bundle, &bundles.staging, |_, _| {
                Err(io::Error::from_raw_os_error(code))
            })
            .unwrap_err();
            assert_eq!(
                err.to_string().contains("download the new version"),
                code == libc::ENOTSUP
            );
            cleanup_staging(&bundles.staging);
            assert_eq!(version_at(&bundles.bundle), "old");
            assert!(!bundles.staging.exists());
        }
    }

    #[test]
    fn startup_removes_stale_staging_but_keeps_a_backup() {
        let bundles = Bundles::new();
        let stale = bundles.staging.clone();
        let backup = create_staging(&bundles.root).unwrap();
        fs::create_dir(backup.join("old.app")).unwrap();
        let unrelated = bundles.root.join("other");
        fs::create_dir(&unrelated).unwrap();
        clean_up_stale_staging(&bundles.bundle);
        assert!(!stale.exists());
        assert!(backup.join("old.app").exists());
        assert!(unrelated.exists());
        assert!(bundles.bundle.exists());
    }
}
