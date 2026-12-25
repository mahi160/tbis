//! Subtitle sync strip (`t`, or Sync subtitles… in the subtitle menu): the selected
//! subtitle's lines as blocks on a window around the playhead, shifted by the current
//! delay, so the gap between a line and the speech under the playhead shows. Enter
//! ("line starts now") sets the delay so the picked line starts at the playhead;
//! `<` `>` pick another line, `−` `+` and dragging the strip move the delay.
//!
//! The lines come from Jellyfin as SRT, so image subtitles have none to show.

use gpui_kit::*;

use crate::components::subtitle_sync::{StripLine, SubtitleStrip, subtitle_strip};
use crate::jellyfin::Fetched;
use crate::mpv::TrackKind;

use super::{PlayerView, SubSyncAlign, SubSyncNext, SubSyncPrevious, ToggleSubSync, subtitles};

/// Seconds the strip shows each side of the playhead.
const HALF_WINDOW: f64 = 20.;

/// One subtitle line, on the file's own clock (before any delay).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Cue {
    pub(super) start: f64,
    pub(super) end: f64,
    pub(super) text: SharedString,
}

enum Lines {
    Loading,
    Ready(Vec<Cue>),
    /// Why there are no lines to show.
    Unavailable(&'static str),
}

/// The open strip's state; dropped with the item it belongs to.
pub(super) struct SubSync {
    /// Subtitle track `lines` were read for; `None` before the first read.
    track: Option<Option<i64>>,
    lines: Lines,
    /// Line `<` `>` picked; `None` follows the line nearest the playhead.
    picked: Option<usize>,
    _fetch: Task<()>,
}

impl SubSync {
    fn new() -> Self {
        Self {
            track: None,
            lines: Lines::Loading,
            picked: None,
            _fetch: Task::ready(()),
        }
    }
}

/// `HH:MM:SS,mmm` (or `.mmm`) in seconds.
fn srt_time(value: &str) -> Option<f64> {
    let (hms, ms) = value.trim().split_once([',', '.'])?;
    let mut parts = hms.split(':').map(|p| p.parse::<f64>().ok());
    let (h, m, s) = (parts.next()??, parts.next()??, parts.next()??);
    Some(h * 3600. + m * 60. + s + ms.parse::<f64>().ok()? / 1000.)
}

/// Text without SRT/ASS markup (`<i>`, `</font>`, `{\an8}`), its lines joined by
/// spaces. Only a `<` opening a tag (a letter or `/` next) or a `{\` override is
/// markup, so `a < b` keeps its text.
fn plain(lines: &[&str]) -> String {
    let text = lines.join(" ");
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let end = match (c, chars.peek()) {
            ('<', Some(n)) if n.is_ascii_alphabetic() || *n == '/' => '>',
            ('{', Some('\\')) => '}',
            _ => {
                out.push(c);
                continue;
            }
        };
        let mut markup = String::from(c);
        let closed = chars.by_ref().any(|n| {
            markup.push(n);
            n == end
        });
        if !closed {
            // never closed: it was text after all
            out.push_str(&markup);
        }
    }
    out.trim().to_owned()
}

/// The cues of an SRT file, by start time; malformed blocks are skipped.
pub(super) fn parse_srt(srt: &str) -> Vec<Cue> {
    let mut cues = Vec::new();
    let mut lines = srt.lines().map(str::trim).peekable();
    while let Some(line) = lines.next() {
        let Some((start, end)) = line.split_once("-->") else {
            continue;
        };
        // the end may carry position hints after the time
        let end = end.split_whitespace().next().unwrap_or_default();
        let mut text = Vec::new();
        while let Some(line) = lines.next_if(|l| !l.is_empty()) {
            text.push(line);
        }
        if let (Some(start), Some(end)) = (srt_time(start), srt_time(end)) {
            cues.push(Cue {
                start,
                end: end.max(start),
                text: plain(&text).into(),
            });
        }
    }
    cues.sort_by(|a, b| a.start.total_cmp(&b.start));
    cues
}

/// The line whose shifted start is nearest `time`, if one is on the strip.
fn nearest(cues: &[Cue], time: f64, delay: f64) -> Option<usize> {
    cues.iter()
        .enumerate()
        .map(|(ix, cue)| (ix, (cue.start + delay - time).abs()))
        .filter(|(_, gap)| *gap <= HALF_WINDOW)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(ix, _)| ix)
}

/// Step from a selected line, or pick the first line in that direction from `time`.
fn pick(cues: &[Cue], picked: Option<usize>, time: f64, step: isize) -> Option<usize> {
    let last = cues.len().checked_sub(1)?;
    let index = match picked {
        Some(ix) => ix.saturating_add_signed(step),
        None => {
            let next = cues.partition_point(|c| c.start < time);
            if step < 0 {
                next.saturating_sub(1)
            } else {
                next
            }
        }
    };
    Some(index.min(last))
}

/// Lines on the strip around `time`, shifted by `delay`, as strip fractions.
fn strip_lines(cues: &[Cue], time: f64, delay: f64, picked: Option<usize>) -> Vec<StripLine> {
    let from = time - HALF_WINDOW;
    let fraction = |t: f64| ((t - from) / (2. * HALF_WINDOW)).clamp(0., 1.) as f32;
    cues.iter()
        .enumerate()
        .filter(|(_, cue)| cue.end + delay >= from && cue.start + delay <= time + HALF_WINDOW)
        .map(|(ix, cue)| StripLine {
            start: fraction(cue.start + delay),
            end: fraction(cue.end + delay),
            picked: picked == Some(ix),
        })
        .collect()
}

impl PlayerView {
    /// Opens the strip, or closes it.
    pub(super) fn toggle_sync(&mut self, cx: &mut Context<Self>) {
        self.playback.sync = match self.playback.sync.take() {
            Some(_) => None,
            None => Some(SubSync::new()),
        };
        self.sync_lines(cx);
        cx.notify();
    }

    pub(super) fn toggle_sync_action(
        &mut self,
        _: &ToggleSubSync,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.toggle_sync(cx);
        self.show_controls(window, cx);
    }

    /// Reads the selected subtitle's lines when the strip is open and the selection
    /// changed since the last read; called on open and on every track-list change.
    pub(super) fn sync_lines(&mut self, cx: &mut Context<Self>) {
        let Some(sync) = self.playback.sync.as_mut() else {
            return;
        };
        let track = self
            .playback
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Subtitle && t.selected);
        let id = track.map(|t| t.id);
        if sync.track == Some(id) {
            return;
        }
        sync.track = Some(id);
        sync.picked = None;
        // a read for the previous track must not land on this one
        sync._fetch = Task::ready(());
        let Some(track) = track else {
            sync.lines = Lines::Unavailable("Turn on a subtitle to sync it");
            return;
        };
        let url = self.playback.item.as_ref().and_then(|item| {
            // a text track the player loaded over a conversion, listed as the file's own
            if let Some(stream) = subtitles::own(item, track.id)
                && item.stream.drawn.is_some()
                && matches!(stream.fetched, Some(Fetched::Srt | Fetched::Ass))
            {
                return Some(self.api.subtitle_url(item, stream.index, "srt"));
            }
            self.api.subtitle_lines_url(
                item,
                track.external.as_deref(),
                track.ff_index,
                track.lang.as_deref(),
            )
        });
        let Some(url) = url else {
            sync.lines = Lines::Unavailable("This subtitle has no text lines to show");
            return;
        };
        sync.lines = Lines::Loading;
        let api = self.api.clone();
        sync._fetch = cx.spawn(async move |this, cx| {
            let lines = match api.text(&url).await {
                Ok(srt) => {
                    let cues = parse_srt(&srt);
                    if cues.is_empty() {
                        Lines::Unavailable("No lines in this subtitle")
                    } else {
                        Lines::Ready(cues)
                    }
                }
                Err(err) => {
                    crate::log::write(&format!("subtitle lines fetch failed: {err}"));
                    Lines::Unavailable("Couldn't load this subtitle's lines")
                }
            };
            this.update(cx, |this, cx| {
                if let Some(sync) = this.playback.sync.as_mut() {
                    sync.lines = lines;
                    cx.notify();
                }
            })
            .ok();
        });
    }

    /// Lines and the picked one (or the nearest), when the strip is open with lines.
    fn sync_view(&self, time: f64, delay: f64) -> Option<(&[Cue], Option<usize>)> {
        let sync = self.playback.sync.as_ref()?;
        let Lines::Ready(cues) = &sync.lines else {
            return None;
        };
        let picked = sync.picked.or_else(|| nearest(cues, time, delay));
        Some((cues, picked))
    }

    /// "Line starts now": the picked line starts at the playhead.
    pub(super) fn sync_align(
        &mut self,
        _: &SubSyncAlign,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let delay = self.sub_delay().unwrap_or_default();
        let Some((cues, Some(ix))) = self.sync_view(self.playback.time, delay) else {
            return;
        };
        let start = cues[ix].start;
        let Some(time) = self
            .mpv
            .as_ref()
            .and_then(|mpv| mpv.property("time-pos")?.parse::<f64>().ok())
        else {
            return;
        };
        if self.set_sub_delay(time - start, window, cx)
            && let Some(sync) = self.playback.sync.as_mut()
        {
            sync.picked = None;
        }
    }

    pub(super) fn sync_previous(
        &mut self,
        _: &SubSyncPrevious,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_pick(-1, window, cx);
    }

    pub(super) fn sync_next(
        &mut self,
        _: &SubSyncNext,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.sync_pick(1, window, cx);
    }

    /// Picks the line `step` away from the picked (or nearest) one.
    fn sync_pick(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        let delay = self.sub_delay().unwrap_or_default();
        let time = self.playback.time;
        let Some((cues, picked)) = self.sync_view(time, delay) else {
            return;
        };
        let picked = pick(cues, picked, time - delay, step);
        if let Some(sync) = self.playback.sync.as_mut() {
            sync.picked = picked;
        }
        self.show_controls(window, cx);
    }

    /// The strip while open, for the bottom of the Player.
    pub(super) fn sync_strip(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let sync = self.playback.sync.as_ref()?;
        let delay = self.sub_delay().unwrap_or_default();
        let time = self.playback.time;
        let (lines, message, picked_text) = match &sync.lines {
            Lines::Loading => (Vec::new(), Some("Loading lines…"), None),
            Lines::Unavailable(why) => (Vec::new(), Some(*why), None),
            Lines::Ready(cues) => {
                let picked = sync.picked.or_else(|| nearest(cues, time, delay));
                let lines = strip_lines(cues, time, delay, picked);
                let message = lines.is_empty().then_some("No lines here");
                let text = picked.map(|ix| cues[ix].text.clone());
                (lines, message, text)
            }
        };
        let on_delay = cx.listener(|this, delay: &f64, window, cx| {
            this.set_sub_delay(*delay, window, cx);
        });
        Some(
            subtitle_strip(
                SubtitleStrip {
                    lines,
                    message: message.map(SharedString::from),
                    picked_text,
                    delay,
                    span: 2. * HALF_WINDOW,
                },
                &self.focus,
                on_delay,
                window,
                cx,
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Cue, nearest, parse_srt, pick, plain, strip_lines};

    const SRT: &str = "1\r\n00:00:05,000 --> 00:00:07,500\r\n<i>Hello</i>\r\nthere\r\n\r\n\
                       2\n00:01:00.250 --> 00:01:02,000 X1:10\n{\\an8}Top\n\n\
                       3\nbroken --> line\nskipped\n";

    fn cue(start: f64, end: f64) -> Cue {
        Cue {
            start,
            end,
            text: "".into(),
        }
    }

    #[test]
    fn srt_cues_parse_without_markup() {
        assert_eq!(
            parse_srt(SRT),
            [
                Cue {
                    start: 5.,
                    end: 7.5,
                    text: "Hello there".into()
                },
                Cue {
                    start: 60.25,
                    end: 62.,
                    text: "Top".into()
                },
            ]
        );
    }

    #[test]
    fn only_real_markup_is_stripped() {
        assert_eq!(plain(&["a < b and c > d"]), "a < b and c > d");
        assert_eq!(plain(&["<font color=\"red\">x</font> {y}"]), "x {y}");
        assert_eq!(plain(&["{\\an8}top", "1 <2"]), "top 1 <2");
    }

    #[test]
    fn picking_steps_through_lines_and_never_past_them() {
        let cues = [cue(10., 12.), cue(30., 31.), cue(100., 101.)];
        assert_eq!(pick(&[], None, 0., 1), None);
        assert_eq!(pick(&[], Some(0), 0., -1), None);
        // nothing picked: from the first line at or after the playhead
        assert_eq!(pick(&cues, None, 20., 0), Some(1));
        assert_eq!(pick(&cues, None, 20., -1), Some(0));
        assert_eq!(pick(&cues, Some(2), 0., 1), Some(2));
        assert_eq!(pick(&cues, Some(0), 0., -1), Some(0));
    }

    #[test]
    fn picking_in_a_gap_uses_the_first_cue_in_each_direction() {
        let cues = [cue(10., 12.), cue(100., 101.), cue(200., 201.)];
        assert_eq!(pick(&cues, None, 50., 1), Some(1));
        assert_eq!(pick(&cues, None, 50., -1), Some(0));
    }

    #[test]
    fn nearest_line_is_on_the_strip_and_follows_the_delay() {
        let cues = [cue(10., 12.), cue(30., 31.), cue(100., 101.)];
        assert_eq!(nearest(&cues, 26., 0.), Some(1));
        // a 15 s delay puts the first line nearest
        assert_eq!(nearest(&cues, 26., 15.), Some(0));
        assert_eq!(nearest(&cues, 60., 0.), None);
    }

    #[test]
    fn strip_shows_shifted_lines_around_the_playhead() {
        let cues = [cue(10., 12.), cue(30., 31.), cue(100., 101.)];
        let lines = strip_lines(&cues, 20., 0., Some(1));
        let shown: Vec<_> = lines.iter().map(|l| (l.start, l.end, l.picked)).collect();
        // the window is 0..40 s
        assert_eq!(shown, [(0.25, 0.3, false), (0.75, 0.775, true)]);
        let later = strip_lines(&cues, 20., 5., None);
        assert_eq!(later[0].start, 0.375);
    }
}
