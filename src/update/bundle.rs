//! Installing a downloaded Windows bundle zip over the install folder, in process.
//! Windows lets a running exe or loaded DLL be renamed but not overwritten, so each
//! replaced file is renamed aside to `<name><staging folder name>.old` and the new one
//! moved in; the next launch deletes the backups of completed updates only. Anything
//! else, including an interrupted update's backups, is left alone. The rules live here,
//! not in `platform/windows`, so their tests run on every OS.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, Cursor, Read, Seek};
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, anyhow, ensure};
use zip::ZipArchive;

const STAGE_PREFIX: &str = ".tbis-update-";
/// Written into a staging folder once its whole swap has succeeded. It is the updater's
/// only evidence that the folder, and the backups named after it, may be deleted.
const COMPLETE_MARKER: &str = "swap-complete";

fn managed_name(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        name.as_str(),
        "tbis.exe" | "license" | "bundled-components.txt" | "licenses" | "components"
    ) || name.ends_with(".dll")
}

fn directory_name(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "licenses" | "components"
    )
}

fn safe_component(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_uppercase();
    !name.is_empty()
        && name.is_ascii()
        && !name.ends_with(['.', ' '])
        && !name
            .chars()
            .any(|ch| ch.is_control() || "<>:\"\\|?*".contains(ch))
        && !matches!(
            stem.as_str(),
            "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
        )
        && !(stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && matches!(stem.chars().last(), Some('1'..='9')))
}

/// Checks every entry before anything is written; returns the top-level names to install.
fn validate(archive: &mut ZipArchive<impl Read + Seek>) -> Result<Vec<String>> {
    let mut paths = BTreeMap::new();
    let mut roots = BTreeMap::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index)?;
        let entry = file.name()?.into_owned();
        let directory = file.is_dir();
        ensure!(!file.is_symlink(), "zip contains a link: {entry}");
        let name = entry.strip_suffix('/').unwrap_or(&entry);
        let parts: Vec<_> = name.split('/').collect();
        ensure!(
            parts.iter().all(|part| safe_component(part)),
            "unsafe zip path: {entry}"
        );
        ensure!(managed_name(parts[0]), "unexpected bundle file: {entry}");
        ensure!(
            if parts.len() > 1 || directory {
                directory_name(parts[0])
            } else {
                !directory_name(parts[0])
            },
            "unexpected bundle layout: {entry}"
        );
        ensure!(
            paths.insert(name.to_ascii_lowercase(), directory).is_none(),
            "duplicate zip path: {entry}"
        );
        let root = roots
            .entry(parts[0].to_ascii_lowercase())
            .or_insert_with(|| parts[0].to_string());
        ensure!(root == parts[0], "inconsistent bundle path casing: {entry}");
    }
    for (name, directory) in &paths {
        if !directory {
            let prefix = format!("{name}/");
            ensure!(
                !paths.keys().any(|path| path.starts_with(&prefix)),
                "zip file/directory collision: {name}"
            );
        }
    }
    for required in ["tbis.exe", "libmpv-2.dll"] {
        ensure!(
            paths.get(required) == Some(&false),
            "bundle is missing {required}"
        );
    }
    Ok(roots.into_values().collect())
}

fn extract(archive: &mut ZipArchive<impl Read + Seek>, stage: &Path) -> Result<()> {
    for index in 0..archive.len() {
        let mut file = archive.by_index(index)?;
        let path = stage.join(file.name()?.as_ref());
        if file.is_dir() {
            fs::create_dir_all(&path)?;
        } else {
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            io::copy(&mut file, &mut fs::File::create(&path)?)
                .with_context(|| format!("can't unpack {}", path.display()))?;
        }
    }
    Ok(())
}

/// Ending of the backups made by the update staged in the folder `stage_name`.
fn aside_suffix(stage_name: &OsStr) -> OsString {
    let mut suffix = stage_name.to_os_string();
    suffix.push(".old");
    suffix
}

/// Unique per update, so a swap never touches an existing file.
fn aside_path(bundle: &Path, stage: &Path, name: &str) -> PathBuf {
    let mut file_name = OsString::from(name);
    file_name.push(aside_suffix(stage.file_name().unwrap_or_default()));
    bundle.join(file_name)
}

fn remove_any(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// `fs::rename`, passed in so tests can fail any one of them.
type Rename<'a> = dyn FnMut(&Path, &Path) -> io::Result<()> + 'a;

/// The user's way to put `live` back by hand, after a rename of ours failed.
fn by_hand(live: &Path, aside: Option<&Path>, err: &io::Error) -> String {
    match aside {
        Some(aside) => format!(
            "replace {} with {} ({err})",
            live.display(),
            aside.display()
        ),
        None => format!("delete {} ({err})", live.display()),
    }
}

/// Moves one staged item into the install, its current version aside. Returns whether
/// there was a current version. A failure also says what is left to do by hand, when
/// the current version could not be put back.
fn swap_one(
    bundle: &Path,
    stage: &Path,
    name: &str,
    rename: &mut Rename,
) -> Result<bool, (anyhow::Error, Option<String>)> {
    let live = bundle.join(name);
    let aside = aside_path(bundle, stage, name);
    let had_old = live.exists();
    if had_old {
        rename(&live, &aside).map_err(|err| (anyhow!("can't move {name} aside: {err}"), None))?;
    }
    if let Err(err) = rename(&stage.join(name), &live) {
        let stranded = (had_old.then(|| rename(&aside, &live).err()).flatten())
            .map(|restore| by_hand(&live, Some(&aside), &restore));
        return Err((anyhow!("can't move {name} into place: {err}"), stranded));
    }
    Ok(had_old)
}

fn swap(bundle: &Path, stage: &Path, names: &[String], rename: &mut Rename) -> Result<()> {
    let mut swapped = Vec::new();
    for name in names {
        match swap_one(bundle, stage, name, rename) {
            Ok(had_old) => swapped.push((name, had_old)),
            Err((cause, stranded)) => {
                return Err(roll_back(bundle, stage, &swapped, cause, stranded, rename));
            }
        }
    }
    Ok(())
}

/// Puts the already swapped items back, newest first. `stranded` is what the item that
/// failed already left to do.
fn roll_back(
    bundle: &Path,
    stage: &Path,
    swapped: &[(&String, bool)],
    cause: anyhow::Error,
    stranded: Option<String>,
    rename: &mut Rename,
) -> anyhow::Error {
    let mut failures: Vec<_> = stranded.into_iter().collect();
    for (name, had_old) in swapped.iter().rev() {
        let live = bundle.join(name);
        let aside = had_old.then(|| aside_path(bundle, stage, name));
        let restored = rename(&live, &stage.join(name)).and_then(|()| match &aside {
            Some(aside) => rename(aside, &live),
            None => Ok(()),
        });
        if let Err(err) = restored {
            failures.push(by_hand(&live, aside.as_deref(), &err));
        }
    }
    if failures.is_empty() {
        cause.context("update failed; restored the current install")
    } else {
        cause.context(format!(
            "update failed and rollback was incomplete. Quit tbis, then {}",
            failures.join("; ")
        ))
    }
}

/// Validates the zip, unpacks it into a staging folder beside the install, then swaps
/// it in. Nothing is written until every entry has passed validation.
pub fn install(bundle: &Path, zip: &[u8]) -> Result<()> {
    let mut archive =
        ZipArchive::new(Cursor::new(zip)).context("downloaded update is not a valid zip")?;
    let names = validate(&mut archive)?;
    let stage = bundle.join(format!("{STAGE_PREFIX}{}", uuid::Uuid::new_v4()));
    fs::create_dir(&stage).context("can't stage an update beside the executable")?;
    let result = extract(&mut archive, &stage)
        .and_then(|()| swap(bundle, &stage, &names, &mut |from, to| fs::rename(from, to)));
    if result.is_ok() {
        // the next launch deletes the folder and its backups; without the marker both stay
        if let Err(err) = fs::File::create(stage.join(COMPLETE_MARKER)) {
            crate::log::write(&format!("update cleanup {}: {err}", stage.display()));
        }
    } else if let Err(err) = fs::remove_dir_all(&stage) {
        // holds only unpacked new files; backups a failed rollback left are beside it
        crate::log::write(&format!("update cleanup {}: {err}", stage.display()));
    }
    result
}

/// Deletes what completed updates left behind: their staging folders and the backups
/// named after them. Returns whether all of that was removed.
pub fn clean_up(bundle: &Path) -> bool {
    let Ok(entries) = fs::read_dir(bundle) else {
        return true;
    };
    let entries: Vec<_> = entries.flatten().collect();
    let mut clean = true;
    for stage in &entries {
        let stage_name = stage.file_name();
        let Some(stage_name) = stage_name.to_str() else {
            continue;
        };
        let completed = stage_name.starts_with(STAGE_PREFIX)
            && stage.file_type().is_ok_and(|kind| kind.is_dir())
            && stage.path().join(COMPLETE_MARKER).is_file();
        if !completed {
            continue;
        }
        let suffix = aside_suffix(stage_name.as_ref());
        let mut removed = true;
        for entry in &entries {
            let backup = entry
                .file_name()
                .to_str()
                .zip(suffix.to_str())
                .and_then(|(name, suffix)| name.strip_suffix(suffix))
                .is_some_and(managed_name);
            if backup && remove_any(&entry.path()).is_err() {
                removed = false;
            }
        }
        // the folder goes last: without it the remaining backups have no owner
        if !removed || fs::remove_dir_all(stage.path()).is_err() {
            clean = false;
        }
    }
    clean
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use zip::CompressionMethod;
    use zip::write::{SimpleFileOptions, ZipWriter};

    use super::*;

    const BASE: [&str; 7] = [
        "tbis.exe",
        "libmpv-2.dll",
        "other.dll",
        "LICENSE",
        "bundled-components.txt",
        "licenses/mpv/COPYING",
        "components/data.bin",
    ];

    fn options() -> SimpleFileOptions {
        SimpleFileOptions::default().compression_method(CompressionMethod::Stored)
    }

    fn zip_of(files: &[&str], symlinks: &[&str]) -> Vec<u8> {
        let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
        for name in files {
            writer.start_file(*name, options()).unwrap();
            writer.write_all(b"new").unwrap();
        }
        for name in symlinks {
            writer.add_symlink(*name, "target", options()).unwrap();
        }
        writer.finish().unwrap().into_inner()
    }

    fn bundle_with(extra: &str) -> Vec<u8> {
        let mut files = BASE.to_vec();
        files.push(extra);
        zip_of(&files, &[])
    }

    fn validated(zip: &[u8]) -> Result<Vec<String>> {
        validate(&mut ZipArchive::new(Cursor::new(zip)).unwrap())
    }

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("tbis-update-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&dir).unwrap();
        dir
    }

    #[test]
    fn accepts_portable_bundle_and_lists_top_level_names() {
        assert_eq!(
            validated(&zip_of(&BASE, &[])).unwrap(),
            [
                "bundled-components.txt",
                "components",
                "libmpv-2.dll",
                "LICENSE",
                "licenses",
                "other.dll",
                "tbis.exe",
            ]
        );
    }

    #[test]
    fn rejects_unsafe_or_unexpected_entries() {
        for name in [
            "../tbis.exe",
            "/tbis.exe",
            "C:/tbis.exe",
            "licenses/../config.json",
            "licenses\\evil",
            "licenses/a:stream",
            "licenses/NUL.txt",
            "licenses/COM1",
            "licenses/LPT¹",
            "licenses/a.",
            "licenses//a",
            "licenses/a ",
            "config.json",
            "tbis.log",
            "other.exe",
            "tbis.exe/payload",
            "licenses",
            "TBIS.EXE",
            "licenses/mpv/COPYING/child",
            "Licenses/other",
        ] {
            assert!(validated(&bundle_with(name)).is_err(), "{name}");
        }
        assert!(validated(&zip_of(&["tbis.exe"], &[])).is_err());
    }

    #[test]
    fn rejects_links() {
        assert!(validated(&zip_of(&BASE, &["licenses/link"])).is_err());
    }

    #[test]
    fn rejects_before_writing_anything() {
        let bundle = temp_dir();
        assert!(install(&bundle, &bundle_with("config.json")).is_err());
        assert_eq!(fs::read_dir(&bundle).unwrap().count(), 0);
        fs::remove_dir_all(bundle).unwrap();
    }

    fn names_in(dir: &Path) -> Vec<String> {
        let mut names: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    #[test]
    fn cleanup_leaves_interrupted_and_legacy_leftovers() {
        let bundle = temp_dir();
        let kept = [
            ".tbis-update-interrupted",
            "libmpv-2.dll.old",
            "libmpv-2.dll.tbis-update-interrupted.old",
            "tbis.exe.old",
            "tbis.exe.tbis-update-interrupted.old",
        ];
        fs::create_dir(bundle.join(kept[0])).unwrap();
        for name in &kept[1..] {
            fs::write(bundle.join(name), "backup").unwrap();
        }
        // a completed update beside them
        let done = bundle.join(".tbis-update-done");
        fs::create_dir(&done).unwrap();
        fs::write(done.join(COMPLETE_MARKER), "").unwrap();
        fs::write(bundle.join("tbis.exe.tbis-update-done.old"), "backup").unwrap();

        assert!(clean_up(&bundle));
        assert_eq!(names_in(&bundle), kept);
        fs::remove_dir_all(bundle).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_backup_that_cannot_be_removed_keeps_its_marker_for_a_retry() {
        use std::os::unix::fs::PermissionsExt as _;

        let bundle = temp_dir();
        let done = bundle.join(".tbis-update-done");
        fs::create_dir(&done).unwrap();
        fs::write(done.join(COMPLETE_MARKER), "").unwrap();
        let locked = bundle.join("licenses.tbis-update-done.old");
        fs::create_dir(&locked).unwrap();
        fs::write(locked.join("COPYING"), "backup").unwrap();
        fs::set_permissions(&locked, fs::Permissions::from_mode(0o500)).unwrap();

        assert!(!clean_up(&bundle));
        assert!(done.join(COMPLETE_MARKER).is_file() && locked.exists());

        fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();
        assert!(clean_up(&bundle));
        assert!(names_in(&bundle).is_empty());
        fs::remove_dir_all(bundle).unwrap();
    }

    #[test]
    fn installs_new_files_and_cleans_up_old_ones_later() {
        let bundle = temp_dir();
        fs::write(bundle.join("tbis.exe"), "old").unwrap();
        fs::write(bundle.join("config.json"), "mine").unwrap();
        fs::write(bundle.join("other.dll.old"), "mine").unwrap();
        fs::create_dir(bundle.join(".tbis-update-mine")).unwrap();
        install(&bundle, &zip_of(&BASE, &[])).unwrap();
        assert_eq!(fs::read(bundle.join("tbis.exe")).unwrap(), b"new");
        let backup = names_in(&bundle)
            .into_iter()
            .find(|name| name.starts_with("tbis.exe.tbis-update-"))
            .unwrap();
        assert_eq!(fs::read(bundle.join(&backup)).unwrap(), b"old");
        assert_eq!(
            fs::read(bundle.join("licenses/mpv/COPYING")).unwrap(),
            b"new"
        );
        assert_eq!(fs::read(bundle.join("config.json")).unwrap(), b"mine");
        assert!(clean_up(&bundle));
        assert!(!bundle.join(&backup).exists());
        assert_eq!(fs::read(bundle.join("other.dll.old")).unwrap(), b"mine");
        assert!(bundle.join(".tbis-update-mine").is_dir());
        assert_eq!(fs::read(bundle.join("tbis.exe")).unwrap(), b"new");
        fs::remove_dir_all(bundle).unwrap();
    }

    #[test]
    fn failed_swap_leaves_old_files_in_place() {
        let bundle = temp_dir();
        let stage = bundle.join(".tbis-update-test");
        fs::create_dir(&stage).unwrap();
        fs::write(bundle.join("tbis.exe"), "old exe").unwrap();
        fs::write(bundle.join("libmpv-2.dll"), "old dll").unwrap();
        fs::write(stage.join("tbis.exe"), "new exe").unwrap();
        // libmpv-2.dll is not staged, so its move fails after tbis.exe was already swapped
        let names = ["tbis.exe".to_string(), "libmpv-2.dll".to_string()];
        assert!(
            swap(&bundle, &stage, &names, &mut |from, to| fs::rename(
                from, to
            ))
            .is_err()
        );
        assert_eq!(fs::read(bundle.join("tbis.exe")).unwrap(), b"old exe");
        assert_eq!(fs::read(bundle.join("libmpv-2.dll")).unwrap(), b"old dll");
        assert_eq!(
            names_in(&bundle),
            [".tbis-update-test", "libmpv-2.dll", "tbis.exe"]
        );
        fs::remove_dir_all(bundle).unwrap();
    }

    #[test]
    fn whichever_rename_fails_nothing_is_lost_or_called_restored() {
        let names = ["a".to_string(), "b".to_string()];
        // renames go: a aside, a in, b aside, b in, then the way back
        for first in 0..4 {
            for second in [None, Some(first + 1), Some(first + 2)] {
                let bundle = temp_dir();
                let stage = bundle.join("stage");
                fs::create_dir(&stage).unwrap();
                for name in &names {
                    fs::write(bundle.join(name), "old").unwrap();
                    fs::write(stage.join(name), "new").unwrap();
                }
                let mut count = 0;
                let mut failed = Vec::new();
                let err = swap(&bundle, &stage, &names, &mut |from, to| {
                    let at = count;
                    count += 1;
                    if at == first || Some(at) == second {
                        failed.push(at);
                        return Err(io::Error::other("injected"));
                    }
                    fs::rename(from, to)
                })
                .unwrap_err();
                let message = format!("{err:#}");
                let mut intact = true;
                for name in &names {
                    let live = fs::read_to_string(bundle.join(name)).ok();
                    if live.as_deref() != Some("old") {
                        intact = false;
                        // the only old copy is where the message says it is
                        let aside = aside_path(&bundle, &stage, name);
                        assert_eq!(fs::read_to_string(&aside).unwrap(), "old");
                        assert!(message.contains(&aside.display().to_string()), "{message}");
                    }
                }
                assert_eq!(
                    message.contains("restored the current install"),
                    intact,
                    "{failed:?}: {message}"
                );
                fs::remove_dir_all(bundle).unwrap();
            }
        }
    }
}
