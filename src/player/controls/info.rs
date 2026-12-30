//! What the Playback info overlay shows, read from mpv.

use crate::components::video::InfoGroup;

use super::super::PlayerView;

pub(super) const INFO_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// Playback info values fixed for a file and its selected tracks; `None` until mpv knows.
#[derive(Clone)]
pub(in crate::player) struct StaticInfo {
    method: Option<String>,
    container: Option<String>,
    video_codec: Option<String>,
    resolution: Option<String>,
    fps: Option<String>,
    colour: Option<String>,
    hwdec: Option<String>,
    audio_codec: Option<String>,
    channels: Option<String>,
}

impl StaticInfo {
    /// Every value known; until then each tick reads them again.
    fn complete(&self) -> bool {
        [
            &self.method,
            &self.container,
            &self.video_codec,
            &self.resolution,
            &self.fps,
            &self.colour,
            &self.hwdec,
            &self.audio_codec,
            &self.channels,
        ]
        .iter()
        .all(|v| v.is_some())
    }
}
impl PlayerView {
    fn text(&self, name: &str) -> Option<String> {
        self.mpv.as_ref()?.text(name)
    }

    fn number(&self, name: &str) -> Option<f64> {
        self.mpv.as_ref()?.number(name)
    }

    /// Stats from mpv, grouped; "—" for whatever it can't report right now. The
    /// file/track values are read until all are known, then reused until the track list
    /// changes; only the live stream stats are read every tick.
    pub(super) fn playback_info(&mut self) -> Vec<InfoGroup> {
        let fixed = match self.playback.info_static.clone() {
            Some(fixed) if fixed.complete() => fixed,
            _ => {
                let fixed = self.static_info();
                self.playback.info_static = Some(fixed.clone());
                fixed
            }
        };
        let or_dash = |v: Option<String>| v.unwrap_or_else(|| "\u{2014}".into());
        let bitrate = match (self.number("video-bitrate"), self.number("audio-bitrate")) {
            (None, None) => None,
            (video, audio) => Some(format!(
                "{:.1} Mb/s",
                (video.unwrap_or(0.) + audio.unwrap_or(0.)) / 1e6
            )),
        };
        let dropped = [
            self.number("frame-drop-count"),
            self.number("decoder-frame-drop-count"),
        ]
        .into_iter()
        .flatten()
        .map(|n| n as u64)
        .reduce(|a, b| a + b)
        .map(|n| n.to_string());
        vec![
            (
                "Stream",
                vec![
                    ("Play method", or_dash(fixed.method)),
                    ("Container", or_dash(fixed.container)),
                    ("Bitrate", or_dash(bitrate)),
                    (
                        "Buffered",
                        or_dash(
                            self.number("demuxer-cache-duration")
                                .map(|s| format!("{s:.0} s ahead")),
                        ),
                    ),
                    ("Dropped frames", or_dash(dropped)),
                ],
            ),
            (
                "Video",
                vec![
                    ("Codec", or_dash(fixed.video_codec)),
                    ("Resolution", or_dash(fixed.resolution)),
                    ("Frame rate", or_dash(fixed.fps)),
                    ("Colour", or_dash(fixed.colour)),
                    ("Hardware decoding", or_dash(fixed.hwdec)),
                ],
            ),
            (
                "Audio",
                vec![
                    ("Codec", or_dash(fixed.audio_codec)),
                    ("Channels", or_dash(fixed.channels)),
                ],
            ),
        ]
    }

    /// Playback info values that only change with the file or the selected tracks.
    fn static_info(&self) -> StaticInfo {
        let resolution = self
            .text("video-params/w")
            .zip(self.text("video-params/h"))
            .map(|(w, h)| format!("{w}\u{d7}{h}"));
        let fps = self
            .number("container-fps")
            .map(|fps| format!("{fps:.3} fps"));
        let gamma = self.text("video-params/gamma");
        let hdr = gamma.as_deref().and_then(|g| match g {
            "pq" => Some("PQ"),
            "hlg" => Some("HLG"),
            _ => None,
        });
        let output = if self.mpv.as_ref().is_some_and(|mpv| mpv.hdr_output()) {
            "HDR display"
        } else {
            "tone-mapped to SDR"
        };
        let colour = match hdr {
            Some(kind) => format!("HDR ({kind}) \u{2192} {output}"),
            None => [self.text("video-params/primaries"), gamma]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
                .join(" / "),
        };
        let method = self
            .playback
            .item
            .as_ref()
            .map(|item| item.stream.route.label().into());
        // "Opus (Opus Interactive Audio Codec)" -> "Opus"
        let codec = |name: &str| {
            self.text(name)
                .map(|c| c.split(" (").next().unwrap_or_default().to_string())
        };
        StaticInfo {
            method,
            container: self.text("file-format"),
            video_codec: codec("video-codec"),
            resolution,
            fps,
            colour: (!colour.is_empty()).then_some(colour),
            hwdec: self
                .text("hwdec-current")
                .map(|h| if h == "no" { "off".into() } else { h }),
            audio_codec: codec("audio-codec"),
            channels: self.text("audio-params/hr-channels"),
        }
    }
}
