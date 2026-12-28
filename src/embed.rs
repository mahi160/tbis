//! `embedded_by_path!`/`embedded_by_name!` bundle files under `assets/<dir>` into
//! `(key, bytes)` pairs, for `assets.rs`'s icon overrides and `fonts.rs`'s embedded
//! font files. [`extract`] writes bundled files to disk for libraries that read paths.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// Writes `files` into `dir` under Application Support and returns that directory;
/// `None` if any write failed, so a later call tries again. A success is kept in `done`.
pub(crate) fn extract(
    done: &OnceLock<PathBuf>,
    dir: &str,
    files: &[(&str, &[u8])],
) -> Option<PathBuf> {
    extract_into(
        done,
        &crate::support_dir::app_support_dir().join(dir),
        files,
    )
}

fn extract_into(done: &OnceLock<PathBuf>, dir: &Path, files: &[(&str, &[u8])]) -> Option<PathBuf> {
    if let Some(dir) = done.get() {
        return Some(dir.clone());
    }
    std::fs::create_dir_all(dir).ok()?;
    for (name, bytes) in files {
        let path = dir.join(name);
        if std::fs::read(&path).is_ok_and(|old| old == *bytes) {
            continue;
        }
        // whole or not at all: a half-written file would be read as the font or shader
        let part = dir.join(format!("{name}.part"));
        std::fs::write(&part, bytes).ok()?;
        std::fs::rename(&part, &path).ok()?;
    }
    Some(done.get_or_init(|| dir.to_path_buf()).clone())
}

/// `embedded_by_path!("icons", ["a.svg", ...])` keys each entry `"<dir>/<name>"`,
/// matching the full path `AssetSource::load` is asked for (`assets.rs`).
macro_rules! embedded_by_path {
    ($dir:literal, [$($name:literal),+ $(,)?]) => {
        [$((concat!($dir, "/", $name), include_bytes!(concat!("../assets/", $dir, "/", $name)))),+]
    };
}
pub(crate) use embedded_by_path;

/// `embedded_by_name!("fonts/onest", ["Onest-Regular.ttf", ...])` keys each entry by
/// `<name>` alone, the on-disk file name [`extract`] writes.
macro_rules! embedded_by_name {
    ($dir:literal, [$($name:literal),+ $(,)?]) => {
        [$(($name, include_bytes!(concat!("../assets/", $dir, "/", $name)))),+]
    };
}
pub(crate) use embedded_by_name;

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use super::extract_into;

    #[test]
    fn a_failed_extraction_is_tried_again() {
        let base = std::env::temp_dir().join(format!("tbis-extract-{}", uuid::Uuid::new_v4()));
        let dir = base.join("files");
        // a file where the folder belongs
        std::fs::create_dir_all(&base).unwrap();
        std::fs::write(&dir, b"").unwrap();
        let done = OnceLock::new();
        let files: [(&str, &[u8]); 1] = [("a", b"whole")];
        assert_eq!(extract_into(&done, &dir, &files), None);

        std::fs::remove_file(&dir).unwrap();
        assert_eq!(extract_into(&done, &dir, &files), Some(dir.clone()));
        assert_eq!(std::fs::read(dir.join("a")).unwrap(), b"whole");
        assert!(!dir.join("a.part").exists());
        std::fs::remove_dir_all(base).unwrap();
    }
}
