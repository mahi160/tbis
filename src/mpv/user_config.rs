//! The user's own mpv.conf: where it is, reading it and saving it safely.

/// `<app support dir>/mpv` (`support_dir.rs`) when it holds an `mpv.conf`: the user's
/// own mpv config for the Player (scripts/shaders it names resolve there too).
/// Absent: mpv runs exactly as without it.
pub(super) fn user_config_dir() -> Option<std::path::PathBuf> {
    let path = user_config_path();
    let dir = path.parent()?.to_path_buf();
    path.is_file().then_some(dir)
}

pub fn user_config_path() -> std::path::PathBuf {
    crate::support_dir::app_support_dir()
        .join("mpv")
        .join("mpv.conf")
}

/// The user's mpv.conf text (Settings), empty when there is none. `Err` when it can't
/// be read, and so must not be saved over.
pub fn user_config() -> std::io::Result<String> {
    read_config(&user_config_path())
}

/// Why mpv.conf was not saved.
#[derive(Debug)]
pub enum SaveError {
    /// The file no longer holds what the edit started from; this is what it holds now.
    Changed(String),
    Io(std::io::Error),
}

impl From<std::io::Error> for SaveError {
    fn from(err: std::io::Error) -> Self {
        Self::Io(err)
    }
}

/// Saves the user's mpv.conf over `base`, the text the edit started from, so another
/// program's changes are not lost. Blank text removes it, so mpv runs on its defaults.
pub fn save_user_config(text: &str, base: &str) -> Result<(), SaveError> {
    replace_user_config(user_config_path(), text, base)
}

fn replace_user_config(path: std::path::PathBuf, text: &str, base: &str) -> Result<(), SaveError> {
    // read again: one that has become unreadable must not be saved over either
    let current = read_config(&path)?;
    if current != base && current != text {
        return Err(SaveError::Changed(current));
    }
    Ok(save_user_config_to(path, text)?)
}

/// The file's text, empty when there is none.
fn read_config(path: &std::path::Path) -> std::io::Result<String> {
    match std::fs::read_to_string(path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        result => result,
    }
}

fn save_user_config_to(path: std::path::PathBuf, text: &str) -> std::io::Result<()> {
    use std::io::{ErrorKind, Write as _};

    if text.trim().is_empty() {
        return match std::fs::remove_file(&path) {
            Err(err) if err.kind() != ErrorKind::NotFound => Err(err),
            _ => Ok(()),
        };
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // a symlinked mpv.conf (dotfiles) stays a link: replace what it points to
    let path = match std::fs::canonicalize(&path) {
        Ok(target) => target,
        Err(err) if err.kind() == ErrorKind::NotFound => path,
        Err(err) => return Err(err),
    };
    // renaming over a file ignores its read-only bit and mode: check and carry them
    let permissions = match std::fs::OpenOptions::new().write(true).open(&path) {
        Ok(file) => Some(file.metadata()?.permissions()),
        Err(err) if err.kind() == ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let tmp = path.with_extension("tbis-tmp");
    let _ = std::fs::remove_file(&tmp);
    let mut file = std::fs::File::create_new(&tmp)?;
    if let Some(permissions) = permissions {
        file.set_permissions(permissions)?;
    }
    file.write_all(text.as_bytes())?;
    file.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("tbis-mpv-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn user_config_is_replaced_whole_or_not_at_all() {
        let dir = temp_dir();
        let path = dir.join("mpv").join("mpv.conf");
        let save = |text: &str| save_user_config_to(path.clone(), text);
        let read = || std::fs::read_to_string(&path).unwrap();

        save("deband=yes").unwrap();
        save("deband=no").unwrap();
        assert_eq!(read(), "deband=no");

        // the temporary file can't be written: the last valid version survives
        let tmp = path.with_extension("tbis-tmp");
        std::fs::create_dir(&tmp).unwrap();
        assert!(save("broken").is_err());
        assert_eq!(read(), "deband=no");
        std::fs::remove_dir(&tmp).unwrap();
        std::fs::write(&tmp, "leftover of an interrupted save").unwrap();
        save("deband=yes").unwrap();
        assert_eq!(read(), "deband=yes");
        assert!(!tmp.exists());

        save(" \n").unwrap();
        assert!(!path.exists());
        save("").unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn user_config_changed_or_unreadable_since_it_was_read_is_not_saved_over() {
        let dir = temp_dir();
        let path = dir.join("mpv.conf");
        let save = |text: &str, base: &str| replace_user_config(path.clone(), text, base);
        let read = || std::fs::read_to_string(&path).unwrap();

        save("mine=1", "").unwrap();
        std::fs::write(&path, "theirs=1").unwrap();
        for text in ["mine=2", " "] {
            let refused = save(text, "mine=1").unwrap_err();
            assert!(matches!(refused, SaveError::Changed(now) if now == "theirs=1"));
            assert_eq!(read(), "theirs=1");
        }
        // already holding the edit is not a conflict
        save("theirs=1", "mine=1").unwrap();

        // no longer text: what it holds can't be shown or kept by the edit
        std::fs::write(&path, [0xff, 0xfe]).unwrap();
        assert!(matches!(save("mine=2", "theirs=1"), Err(SaveError::Io(_))));
        assert_eq!(std::fs::read(&path).unwrap(), [0xff, 0xfe]);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn user_config_keeps_its_permissions_and_symlink() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};

        let dir = temp_dir();
        let (target, link) = (dir.join("dotfile"), dir.join("mpv.conf"));
        let mode = |mode| std::fs::Permissions::from_mode(mode);
        std::fs::write(&target, "old").unwrap();
        std::fs::set_permissions(&target, mode(0o600)).unwrap();
        symlink(&target, &link).unwrap();

        save_user_config_to(link.clone(), "new").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        let saved = std::fs::metadata(&target).unwrap().permissions();
        assert_eq!(saved.mode() & 0o777, 0o600);

        std::fs::set_permissions(&target, mode(0o400)).unwrap();
        assert!(save_user_config_to(link, "newer").is_err());
        assert_eq!(std::fs::read_to_string(&target).unwrap(), "new");
        std::fs::remove_dir_all(dir).unwrap();
    }

    /// Another program holding mpv.conf open: the save succeeds or the original stays whole.
    #[cfg(windows)]
    #[test]
    fn user_config_held_by_another_program_is_saved_or_kept() {
        use std::os::windows::fs::OpenOptionsExt as _;
        // FILE_SHARE_* masks: nothing, read, read+write, read+write+delete
        for share in [0, 1, 3, 7] {
            let dir = temp_dir();
            let path = dir.join("mpv.conf");
            std::fs::write(&path, "old=1").unwrap();
            let holder = std::fs::OpenOptions::new()
                .read(true)
                .share_mode(share)
                .open(&path)
                .unwrap();

            let saved = save_user_config_to(path.clone(), "new=2");
            drop(holder);

            println!("share mode {share}: {saved:?}");
            let expected = if saved.is_ok() { "new=2" } else { "old=1" };
            assert_eq!(std::fs::read_to_string(&path).unwrap(), expected, "{share}");
            // once released, the next save works and leaves no temporary file
            save_user_config_to(path.clone(), "new=3").unwrap();
            assert_eq!(std::fs::read_to_string(&path).unwrap(), "new=3");
            assert!(!path.with_extension("tbis-tmp").exists());
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
}
