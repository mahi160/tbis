//! The subtitle copies the player fetches over a conversion, from naming to removal.

use std::path::Path;

use crate::jellyfin::Fetched;
use crate::mpv::Track;

/// Fetched tracks are kept in the app's own folder under this.
const COPY_PREFIX: &str = "conversion-subtitle-";

pub(super) fn copy_name(index: i64, format: Fetched) -> String {
    format!("{COPY_PREFIX}{index}.{}", format.extension())
}

/// The stream index of the fetched copy mpv knows as `external`.
pub(super) fn copy_index(external: &str) -> Option<i64> {
    let name = Path::new(external).file_name()?.to_str()?;
    name.strip_prefix(COPY_PREFIX)?
        .split('.')
        .next()?
        .parse()
        .ok()
}

/// mpv's `sid` for the fetched copy of stream `index`, once it has been added.
pub(super) fn copy(tracks: &[Track], index: i64) -> Option<i64> {
    tracks
        .iter()
        .find(|t| t.external.as_deref().and_then(copy_index) == Some(index))
        .map(|t| t.id)
}

/// Drops the fetched copies, which are only good for the Player that fetched them.
pub(super) fn remove_copies(dir: &Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if (entry.file_name().to_str()).is_some_and(|name| name.starts_with(COPY_PREFIX)) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Writes the 1080p canvas into a `VobSub` track that declares none, so mpv places it
/// as it does in Direct Play. Its header is the text of an .idx file: the spaces in the
/// palette make room, so the file's length and element sizes still hold.
pub(super) fn declare_canvas(mks: &mut [u8]) {
    const PALETTE: &[u8] = b"palette: ";
    let Some(start) = mks.windows(PALETTE.len()).position(|at| at == PALETTE) else {
        return;
    };
    let line = &mut mks[start..];
    let Some(len) = line.iter().position(|byte| *byte == b'\n') else {
        return;
    };
    let colors = String::from_utf8_lossy(&line[PALETTE.len()..len]).replace(", ", ",");
    let sized = format!("size:1920x1080\npalette:{colors}");
    if sized.len() <= len {
        line[..len].fill(b' ');
        line[..sized.len()].copy_from_slice(sized.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::declare_canvas;
    use super::{copy_name, remove_copies};
    use crate::jellyfin::Fetched;

    #[test]
    fn a_canvas_is_declared_without_moving_the_rest_of_the_file() {
        let header = b"..palette: 000000, 0000ff, 00ff00, ff0000, ffff00, ff00ff, 00ffff, ffffff, \
            808000, 8080ff, 800080, 80ff80, 008080, ff8080, 555555, aaaaaa\n..";
        let mut mks = header.to_vec();
        declare_canvas(&mut mks);
        assert_eq!(mks.len(), header.len());
        let text = String::from_utf8(mks).unwrap();
        let mut lines = text.lines();
        assert_eq!(lines.next(), Some("..size:1920x1080"));
        assert!(lines.next().unwrap().starts_with("palette:000000,0000ff,"));
        assert_eq!(lines.next(), Some(".."));

        // no room for it: left as it was
        let mut short = b"palette: 000000, 0000ff\n".to_vec();
        declare_canvas(&mut short);
        assert_eq!(short, b"palette: 000000, 0000ff\n");
    }

    #[test]
    fn removing_copies_leaves_every_other_file() {
        let dir = std::env::temp_dir().join(format!("tbis-copies-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let copy = dir.join(copy_name(3, Fetched::Srt));
        let other = dir.join("config.json");
        for file in [&copy, &other] {
            std::fs::write(file, b"x").unwrap();
        }
        remove_copies(&dir);
        assert!(!copy.exists() && other.exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
