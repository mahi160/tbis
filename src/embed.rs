//! `embedded_by_path!`/`embedded_by_name!` bundle files under `assets/<dir>` into
//! `(key, bytes)` pairs, for `assets.rs`'s icon overrides and `fonts.rs`'s embedded
//! font files. [`extract`] writes bundled files to disk for libraries that read paths.

use std::path::PathBuf;

/// Writes `files` into `dir` under Application Support and returns that directory;
/// `None` if any write failed.
pub(crate) fn extract(dir: &str, files: &[(&str, &[u8])]) -> Option<PathBuf> {
    let dir = crate::support_dir::app_support_dir().join(dir);
    std::fs::create_dir_all(&dir).ok()?;
    for (name, bytes) in files {
        std::fs::write(dir.join(name), bytes).ok()?;
    }
    Some(dir)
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
