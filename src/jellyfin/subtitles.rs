//! How the Player loads subtitles: the streams the server lists, and which of them the
//! player can show itself over a conversion.

use super::types::{Attachment, PlaybackItem, StreamInfo, file_index};

impl StreamInfo {
    /// Whether the player can load this subtitle itself over a conversion, and how.
    /// `fonts`: the file carries fonts for its styled tracks. `hd`: its picture is.
    fn fetched(&self, fonts: bool, hd: bool) -> Option<Fetched> {
        if self.is_external || !self.supports_external_stream {
            return None;
        }
        let codec = self.codec.as_deref().unwrap_or_default();
        let is = |names: &[&str]| names.iter().any(|name| codec.eq_ignore_ascii_case(name));
        if is(&["ass", "ssa"]) {
            // the fonts stay in the file, so only the server draws these as intended
            (!fonts).then_some(Fetched::Ass)
        } else if is(&["dvdsub", "dvd_subtitle"]) {
            match (self.width, hd) {
                (Some(_), _) => Some(Fetched::VobSub {
                    declare_canvas: false,
                }),
                // only a 1080p canvas is known to be what no declared size means
                (None, true) => Some(Fetched::VobSub {
                    declare_canvas: true,
                }),
                (None, false) => None,
            }
        } else {
            self.is_text_subtitle_stream.then_some(Fetched::Srt)
        }
    }
}

impl PlaybackItem {
    /// The playing source's subtitles as Direct Play numbers them: the file's own
    /// streams first, then the sidecars.
    pub fn subtitle_streams(&self) -> Vec<ServerStream> {
        self.streams("Subtitle")
    }

    /// The playing source's audio streams inside the file, as Direct Play lists them.
    pub fn audio_streams(&self) -> Vec<ServerStream> {
        let mut streams = self.streams("Audio");
        streams.retain(|s| !s.external);
        streams
    }

    fn streams(&self, kind: &str) -> Vec<ServerStream> {
        let all = self
            .source()
            .map_or(&[][..], |source| source.media_streams.as_slice());
        let hd = all
            .iter()
            .any(|s| s.kind == "Video" && s.width.is_some_and(|width| width > 1024));
        let fonts = self
            .source()
            .is_some_and(|source| source.media_attachments.iter().any(Attachment::is_font));
        let mut streams: Vec<_> = all
            .iter()
            .filter(|s| s.kind == kind)
            .map(|s| ServerStream {
                index: s.index,
                file_index: (!s.is_external).then(|| file_index(all, s.index)),
                title: s.display_title.clone().unwrap_or_default(),
                name: s.title.clone(),
                lang: s.language.clone(),
                external: s.is_external,
                fetched: s.fetched(fonts, hd),
            })
            .collect();
        streams.sort_by_key(|s| s.external);
        streams
    }
}

pub struct ServerStream {
    /// Jellyfin's number, which its requests take.
    pub index: i64,
    /// mpv's number for a track inside the file.
    pub file_index: Option<i64>,
    pub title: String,
    /// The container's own title tag.
    pub name: Option<String>,
    pub lang: Option<String>,
    pub external: bool,
    /// Set when the player can load it over a conversion, instead of the server
    /// drawing it into the picture.
    pub fetched: Option<Fetched>,
}

/// The form a subtitle is loaded in over a conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fetched {
    Srt,
    Ass,
    /// Image subtitles; `declare_canvas` when the track names no size for them.
    VobSub {
        declare_canvas: bool,
    },
}

impl Fetched {
    /// The `Stream.{}` the server is asked for.
    pub fn extension(self) -> &'static str {
        match self {
            Self::Srt => "srt",
            Self::Ass => "ass",
            Self::VobSub { .. } => "mks",
        }
    }
}
