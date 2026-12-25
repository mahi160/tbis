use std::collections::HashMap;
use std::rc::Rc;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Session {
    pub server: String,
    pub user_id: String,
    pub user_name: String,
    pub token: String,
}

/// Order of the Movies and Series pages. Ties fall back to name.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Sort {
    Name,
    #[default]
    DateAdded,
    Year,
    Rating,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Name, Sort::DateAdded, Sort::Year, Sort::Rating];

    pub fn label(self) -> &'static str {
        match self {
            Sort::Name => "Name",
            Sort::DateAdded => "Date added",
            Sort::Year => "Year",
            Sort::Rating => "Rating",
        }
    }

    /// Series "added" means newest Episode, like the Home Series row.
    pub(super) fn query(self, kind: Kind) -> &'static str {
        match (self, kind) {
            (Sort::Name, _) => "SortBy=SortName&SortOrder=Ascending",
            (Sort::DateAdded, Kind::Series) => {
                "SortBy=DateLastContentAdded,SortName&SortOrder=Descending,Ascending"
            }
            (Sort::DateAdded, _) => "SortBy=DateCreated,SortName&SortOrder=Descending,Ascending",
            (Sort::Year, _) => "SortBy=ProductionYear,SortName&SortOrder=Descending,Ascending",
            (Sort::Rating, _) => "SortBy=CommunityRating,SortName&SortOrder=Descending,Ascending",
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Item {
    pub id: String,
    /// Series of an Episode.
    pub series_id: Option<String>,
    /// Season of an Episode.
    pub season_id: Option<String>,
    pub name: String,
    pub production_year: Option<i32>,
    #[serde(default)]
    pub(super) image_tags: HashMap<String, String>,
    #[serde(default)]
    pub(super) backdrop_image_tags: Vec<String>,
    /// Series art for Episodes.
    pub(super) parent_thumb_item_id: Option<String>,
    pub(super) parent_thumb_image_tag: Option<String>,
    pub(super) parent_backdrop_item_id: Option<String>,
    #[serde(default)]
    pub(super) parent_backdrop_image_tags: Vec<String>,
    #[serde(default)]
    pub user_data: UserData,
    /// Episodes only.
    pub series_name: Option<String>,
    /// Season number (Episodes only).
    pub parent_index_number: Option<i32>,
    /// Episode number, or season number for a season.
    pub index_number: Option<i32>,
    pub run_time_ticks: Option<i64>,
    /// ISO 8601 air/release date, e.g. `2024-05-01T00:00:00.0000000Z`.
    pub premiere_date: Option<String>,
    pub overview: Option<String>,
    /// Detail-page metadata; single-item requests carry them, list requests mostly don't.
    pub community_rating: Option<f32>,
    /// Critics score, 0-100.
    pub critic_rating: Option<f32>,
    /// Age rating, e.g. `PG-13`, `TV-MA`.
    pub official_rating: Option<String>,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub people: Vec<Person>,
    /// Streams of the default media source; single-item requests only.
    #[serde(default)]
    media_streams: Vec<StreamInfo>,
    /// unverified: assumes the server always sends `Type`; falls back to `Kind::Other`
    /// when it's missing or not one of the kinds this app knows about (e.g. Season).
    #[serde(rename = "Type", default)]
    pub kind: Kind,
}

impl Item {
    /// What a click on this item's title opens: an Episode's Series, else itself.
    /// The stub only needs id/name/kind; Series detail loads the rest.
    pub fn detail_target(&self) -> Item {
        match (&self.kind, &self.series_id) {
            (Kind::Episode, Some(series_id)) => Item {
                id: series_id.clone(),
                name: self.series_name.clone().unwrap_or_default(),
                kind: Kind::Series,
                ..Item::default()
            },
            _ => self.clone(),
        }
    }

    /// Special format tags (4K, HDR kind, premium audio, surround); see `media_tags`.
    pub fn media_tags(&self) -> Vec<&'static str> {
        media_tags(&self.media_streams)
    }

    /// `S02E03 · Name`, or just the name when numbers are missing.
    pub fn episode_label(&self) -> String {
        match (self.parent_index_number, self.index_number) {
            (Some(season), Some(episode)) => {
                format!(
                    "{} · {}",
                    episode_code(season, episode),
                    self.display_name()
                )
            }
            _ => self.name.clone(),
        }
    }

    /// Name without a leading "Anything - S04E15 - " matching this Episode's own numbers.
    pub fn display_name(&self) -> &str {
        let (Some(season), Some(episode)) = (self.parent_index_number, self.index_number) else {
            return &self.name;
        };
        for (at, sep) in self.name.match_indices(" - ") {
            let rest = &self.name[at + sep.len()..];
            if let Some((code, title)) = rest.split_once(" - ")
                && !title.trim().is_empty()
                && code_matches(code, season, episode)
            {
                return title;
            }
        }
        &self.name
    }
}

/// One audio/video/subtitle stream: format facts for media tags, and what a sidecar
/// subtitle needs.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct StreamInfo {
    #[serde(rename = "Type")]
    pub(super) kind: String,
    #[serde(default)]
    pub(super) index: i64,
    #[serde(default)]
    pub(super) is_external: bool,
    pub(super) language: Option<String>,
    /// The container's own title tag, as mpv reports it for an embedded track.
    pub(super) title: Option<String>,
    codec: Option<String>,
    profile: Option<String>,
    pub(super) display_title: Option<String>,
    width: Option<i32>,
    height: Option<i32>,
    channels: Option<i32>,
    video_range: Option<String>,
    video_range_type: Option<String>,
    #[serde(default)]
    pub(super) is_default: bool,
    /// Text (SRT, ASS, ...) rather than image (PGS, VobSub) subtitles.
    #[serde(default)]
    pub(super) is_text_subtitle_stream: bool,
    /// The server will serve this subtitle on its own.
    #[serde(default)]
    supports_external_stream: bool,
}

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

/// Tags only for formats worth calling out, best first: 4K, HDR kind, premium audio,
/// surround layout (e.g. `4K`, `Dolby Vision`, `Dolby Atmos`, `7.1`). Plain HD/SD,
/// SDR, stereo, and ordinary codecs get none.
fn media_tags(streams: &[StreamInfo]) -> Vec<&'static str> {
    let mut tags = Vec::new();
    if let Some(video) = streams.iter().find(|s| s.kind == "Video") {
        let (w, h) = (video.width.unwrap_or(0), video.height.unwrap_or(0));
        if w >= 3200 || h >= 2000 {
            tags.push("4K");
        }
        let range = video.video_range_type.as_deref().unwrap_or_default();
        tags.extend(match range {
            _ if range.starts_with("DOVI") => Some("Dolby Vision"),
            "HDR10Plus" => Some("HDR10+"),
            "HDR10" => Some("HDR10"),
            "HLG" => Some("HLG"),
            _ if video.video_range.as_deref() == Some("HDR") => Some("HDR"),
            _ => None,
        });
    }
    let mut audio_streams = streams.iter().filter(|s| s.kind == "Audio");
    let audio = audio_streams
        .clone()
        .find(|s| s.is_default)
        .or_else(|| audio_streams.next());
    if let Some(audio) = audio {
        let text =
            |field: &Option<String>| field.as_deref().unwrap_or_default().to_ascii_lowercase();
        let (profile, title) = (text(&audio.profile), text(&audio.display_title));
        let atmos = profile.contains("atmos") || title.contains("atmos");
        tags.extend(match text(&audio.codec).as_str() {
            _ if atmos => Some("Dolby Atmos"),
            "truehd" => Some("Dolby TrueHD"),
            "eac3" => Some("Dolby Digital+"),
            "ac3" => Some("Dolby Digital"),
            "dts" if profile.contains("dts:x") || title.contains("dts:x") => Some("DTS:X"),
            "dts" if profile.contains("ma") => Some("DTS-HD MA"),
            "dts" => Some("DTS"),
            _ => None,
        });
        tags.extend(match audio.channels {
            Some(8) => Some("7.1"),
            Some(6) => Some("5.1"),
            _ => None,
        });
    }
    tags
}

/// Cast or crew member of an item.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Person {
    pub id: String,
    pub name: String,
    /// Character played, for actors.
    pub role: Option<String>,
    /// `Actor`, `Director`, `Writer`, ...
    #[serde(rename = "Type")]
    pub kind: Option<String>,
    pub(super) primary_image_tag: Option<String>,
}

/// `S04E15`, zero-padded; the one format used everywhere an Episode's numbers show.
pub fn episode_code(season: i32, episode: i32) -> String {
    format!("S{season:02}E{episode:02}")
}

/// `S04E15` or `S04E18-19` (any case, any zero padding) naming this season and first episode.
fn code_matches(code: &str, season: i32, episode: i32) -> bool {
    let number = |s: &str| {
        (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
            .then(|| s.parse::<i32>().ok())
            .flatten()
    };
    let code = code.to_ascii_uppercase();
    let Some((s, e)) = code.strip_prefix('S').and_then(|c| c.split_once('E')) else {
        return false;
    };
    let (first, last) = e.split_once('-').unwrap_or((e, e));
    number(s) == Some(season) && number(first) == Some(episode) && number(last).is_some()
}

/// Item type searched on its own, so one type can't crowd out the others; also
/// `Item::kind`, read off the server's own `Type` field.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub enum Kind {
    Movie,
    Series,
    Episode,
    /// Season and anything else this app doesn't render its own way.
    #[serde(other)]
    #[default]
    Other,
}

impl Kind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Kind::Movie => "Movie",
            Kind::Series => "Series",
            Kind::Episode => "Episode",
            Kind::Other => "Item",
        }
    }
}

/// A Jellyfin media folder that holds Movies or Series.
#[derive(Clone, Debug, PartialEq)]
pub struct Library {
    pub id: String,
    pub name: String,
    pub kind: Kind,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserData {
    #[serde(default)]
    pub played: bool,
    #[serde(default)]
    pub playback_position_ticks: i64,
    /// Only present while partly watched.
    pub played_percentage: Option<f64>,
    #[serde(default)]
    pub is_favorite: bool,
    #[serde(default)]
    pub play_count: u32,
    /// ISO 8601, e.g. `2024-05-01T20:15:00.0000000Z`.
    pub last_played_date: Option<String>,
}

/// New user data for one item, pushed by the server.
#[derive(Clone, Debug, PartialEq)]
pub struct UserDataChange {
    /// Normalised with `normalize_id`.
    pub item_id: String,
    pub data: UserData,
}

/// Jellyfin ids as `Item::id` holds them: 32 lowercase hex digits, no dashes.
pub fn normalize_id(id: &str) -> String {
    id.replace('-', "").to_ascii_lowercase()
}

/// [`apply_user_data`] for items shared with the cards that draw them: only a changed
/// one is cloned.
pub fn apply_user_data_shared(items: &mut [Rc<Item>], changes: &[UserDataChange]) -> bool {
    let mut changed = false;
    for item in items {
        let latest = changes.iter().rev().find(|c| c.item_id == item.id);
        if let Some(change) = latest
            && item.user_data != change.data
        {
            Rc::make_mut(item).user_data = change.data.clone();
            changed = true;
        }
    }
    changed
}

/// Copies pushed user data onto matching items; true when any changed, so the caller re-renders.
pub fn apply_user_data(items: &mut [Item], changes: &[UserDataChange]) -> bool {
    let mut changed = false;
    for item in items {
        for change in changes {
            if item.id == change.item_id && item.user_data != change.data {
                item.user_data = change.data.clone();
                changed = true;
            }
        }
    }
    changed
}

/// Fresh per-play details: which file to stream and where to resume.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PlaybackItem {
    pub id: String,
    /// Episodes only; used to find the next Episode.
    pub series_id: Option<String>,
    #[serde(default)]
    pub(super) media_sources: Vec<MediaSource>,
    /// Which of `media_sources` this play uses; negotiation may move it off the first.
    #[serde(default)]
    pub user_data: UserData,
    #[serde(default)]
    pub chapters: Vec<Chapter>,
    #[serde(default)]
    trickplay: HashMap<String, HashMap<String, TrickplayInfo>>,
    /// How this play streams; filled in by `Api::playback_item`.
    #[serde(skip)]
    pub stream: Stream,
}

/// Negotiated stream of the item's own media source; the URL may contain credentials.
#[derive(Default)]
pub struct Stream {
    pub url: String,
    /// PlaySessionId every report of this play carries: the server's, else our own.
    pub session_id: String,
    pub route: Route,
    /// Set for a capped conversion, which carries none of the file's subtitle tracks:
    /// the stream index of the one drawn into its picture, if any.
    pub drawn: Option<Option<i64>>,
    /// The audio stream index a capped conversion holds, when the server names it.
    pub audio: Option<i64>,
    /// The limit in Mbps it was negotiated under; Auto's choice when on Auto.
    pub cap: Option<u32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Route {
    /// The original file's bytes; no server job.
    #[default]
    DirectPlay,
    /// A server ffmpeg job under the stream's session, torn down when playback ends.
    Server(Conversion),
}

/// What the server's job does to the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Conversion {
    Remux,
    Audio,
    Video,
    Unknown,
}

impl Route {
    /// Only the unchanged file preserves the container's source stream indexes.
    pub fn uses_source_indexes(self) -> bool {
        self == Self::DirectPlay
    }

    /// Whether the server runs a job for this play that must be stopped.
    pub fn has_encoder(self) -> bool {
        matches!(self, Self::Server(_))
    }

    /// Jellyfin's `PlayMethod` name for this route.
    pub fn play_method(self) -> &'static str {
        match self {
            Self::DirectPlay => "DirectPlay",
            Self::Server(Conversion::Remux) => "DirectStream",
            Self::Server(_) => "Transcode",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::DirectPlay => "Direct play",
            Self::Server(Conversion::Remux) => "Remux",
            Self::Server(Conversion::Audio) => "Audio conversion",
            Self::Server(Conversion::Video) => "Video conversion",
            Self::Server(Conversion::Unknown) => "Server stream (conversion unknown)",
        }
    }
}

impl PlaybackItem {
    /// Special format tags shown beside the Player's clock; see `media_tags`. None for
    /// a conversion, which no longer has the file's formats.
    pub fn media_tags(&self) -> Vec<&'static str> {
        if self.stream.route.has_encoder() && self.stream.route != Route::Server(Conversion::Remux)
        {
            return Vec::new();
        }
        self.source()
            .map_or_else(Vec::new, |s| media_tags(&s.media_streams))
    }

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

    /// The playing source's bits per second.
    pub fn bitrate(&self) -> Option<u64> {
        self.source()?.bitrate
    }

    /// The subtitle stream the server would pick for this user.
    pub fn default_subtitle_index(&self) -> Option<i64> {
        self.source()?.default_subtitle_stream_index
    }
}

/// The streams a conversion should carry, by Jellyfin's numbers. No audio leaves the
/// server's default; no subtitle draws none.
#[derive(Clone, Copy, Debug, Default)]
pub struct Picks {
    pub audio: Option<i64>,
    pub subtitle: Option<i64>,
}

/// The number mpv gives the file's stream that Jellyfin calls `index`. Jellyfin also
/// counts the files beside the video, and may number them first.
pub(super) fn file_index(streams: &[StreamInfo], index: i64) -> i64 {
    let beside = |s: &&StreamInfo| s.is_external && s.index < index;
    index - streams.iter().filter(beside).count() as i64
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

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct MediaSource {
    pub(super) id: String,
    pub(super) default_subtitle_stream_index: Option<i64>,
    /// The whole file, in bits per second.
    bitrate: Option<u64>,
    #[serde(default)]
    pub(super) media_streams: Vec<StreamInfo>,
    #[serde(default)]
    media_attachments: Vec<Attachment>,
}

/// A file carried inside the video's container.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Attachment {
    mime_type: Option<String>,
}

impl Attachment {
    fn is_font(&self) -> bool {
        let mime = self.mime_type.as_deref().unwrap_or_default();
        mime.contains("font") || mime.contains("opentype")
    }
}

/// A chapter marker; Jellyfin's own (possibly auto-generated), not mpv's embedded ones --
/// present on more files and carries a name.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct Chapter {
    pub name: Option<String>,
    start_position_ticks: i64,
}

/// Server-detected range the Player offers to skip (Jellyfin 10.10+ media segments).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    pub kind: SegmentKind,
    pub start: f64,
    pub end: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SegmentKind {
    Intro,
    /// Credits.
    Outro,
}

impl Chapter {
    pub fn start_seconds(&self) -> f64 {
        ticks_to_seconds(self.start_position_ticks)
    }
}

/// One sprite-sheet resolution of scrub-preview tiles for a `MediaSource`.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct TrickplayInfo {
    pub width: i32,
    pub height: i32,
    pub tile_width: i32,
    pub tile_height: i32,
    pub thumbnail_count: i32,
    pub interval: i32,
}

impl TrickplayInfo {
    /// Which sprite tile holds the thumbnail closest to `seconds`, and that
    /// thumbnail's pixel offset within the tile.
    pub fn thumbnail_at(&self, seconds: f64) -> (i32, i32, i32) {
        let tile_width = self.tile_width.max(1);
        let per_tile = (tile_width * self.tile_height).max(1);
        let index = ((seconds * 1000. / self.interval.max(1) as f64) as i32)
            .clamp(0, (self.thumbnail_count - 1).max(0));
        let in_tile = index % per_tile;
        let (col, row) = (in_tile % tile_width, in_tile / tile_width);
        (index / per_tile, col * self.width, row * self.height)
    }
}

/// An external (sidecar) text subtitle: not muxed into the stream mpv loads, so it
/// needs its own `sub-add` once the file is open.
pub struct ExternalSubtitle {
    pub url: String,
    pub title: String,
    pub lang: String,
    pub is_default: bool,
}

impl PlaybackItem {
    /// The item's own media source, the only version tbis plays.
    pub(super) fn source(&self) -> Option<&MediaSource> {
        self.media_sources.iter().find(|m| m.id == self.id)
    }

    pub fn resume_seconds(&self) -> f64 {
        ticks_to_seconds(self.user_data.playback_position_ticks)
    }

    /// Widest available trickplay sprite sheet for the media source mpv is playing.
    pub fn trickplay(&self) -> Option<TrickplayInfo> {
        self.trickplay
            .get(&self.id)?
            .values()
            .max_by_key(|t| t.width)
            .copied()
    }
}

pub enum Report {
    Start,
    Progress,
    Stopped,
}

const TICKS_PER_SECOND: f64 = 10_000_000.0;

pub(super) fn ticks_to_seconds(ticks: i64) -> f64 {
    ticks as f64 / TICKS_PER_SECOND
}

pub(super) fn seconds_to_ticks(seconds: f64) -> i64 {
    (seconds * TICKS_PER_SECOND) as i64
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PublicUser {
    pub name: String,
    #[serde(default)]
    pub has_password: bool,
}

#[cfg(test)]
mod tests {
    use super::{Item, UserData, UserDataChange, apply_user_data};

    #[test]
    fn apply_user_data_updates_only_matching_items() {
        let mut items = [Item::default(), Item::default()];
        items[0].id = "a".into();
        items[1].id = "b".into();
        let change = UserDataChange {
            item_id: "a".into(),
            data: UserData {
                played: true,
                ..UserData::default()
            },
        };
        assert!(apply_user_data(&mut items, std::slice::from_ref(&change)));
        assert!(items[0].user_data.played);
        assert!(!items[1].user_data.played);
        assert!(!apply_user_data(&mut items, &[change]));
        assert!(!apply_user_data(
            &mut items,
            &[UserDataChange {
                item_id: "z".into(),
                data: UserData {
                    played: true,
                    ..UserData::default()
                },
            }]
        ));
    }

    fn episode(name: &str, season: i32, number: i32) -> Item {
        serde_json::from_value(serde_json::json!({
            "Id": "x", "Name": name, "ParentIndexNumber": season, "IndexNumber": number
        }))
        .unwrap()
    }

    #[::core::prelude::v1::test]
    fn strips_matching_episode_code() {
        let label = |name, s, e| episode(name, s, e).episode_label();
        assert_eq!(
            label("The Office (US) - S04E15 - Night Out", 4, 15),
            "S04E15 · Night Out"
        );
        assert_eq!(
            label("The Office (US) - S04E18-19 - Goodbye, Toby", 4, 18),
            "S04E18 · Goodbye, Toby"
        );
        assert_eq!(
            label("A - B - s4e15 - Title - Part 2", 4, 15),
            "S04E15 · Title - Part 2"
        );
        // code for another episode, or no code: untouched
        assert_eq!(
            label("Show - S04E16 - Night Out", 4, 15),
            "S04E15 · Show - S04E16 - Night Out"
        );
        assert_eq!(
            label("Before - After - End", 1, 1),
            "S01E01 · Before - After - End"
        );
        assert_eq!(
            label("Show - S04E15 - ", 4, 15),
            "S04E15 · Show - S04E15 - "
        );
        assert_eq!(label("Pilot", 1, 1), "S01E01 · Pilot");
    }

    #[test]
    fn a_converted_stream_claims_none_of_the_files_formats() {
        let mut item: super::PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "m",
            "MediaSources": [{"Id": "m", "MediaStreams": [
                {"Type": "Video", "Width": 3840, "Height": 1600, "VideoRangeType": "HDR10"},
            ]}]
        }))
        .unwrap();
        for (route, tags) in [
            (super::Route::DirectPlay, &["4K", "HDR10"][..]),
            (
                super::Route::Server(super::Conversion::Remux),
                &["4K", "HDR10"],
            ),
            (super::Route::Server(super::Conversion::Video), &[]),
        ] {
            item.stream.route = route;
            assert_eq!(item.media_tags(), tags);
        }
    }

    #[test]
    fn media_tags_from_streams() {
        let item: Item = serde_json::from_value(serde_json::json!({
            "Id": "m", "Name": "Movie",
            "MediaStreams": [
                {"Type": "Video", "Width": 3840, "Height": 1600, "VideoRange": "HDR", "VideoRangeType": "DOVIWithHDR10"},
                {"Type": "Audio", "Codec": "eac3", "Channels": 6},
                {"Type": "Audio", "Codec": "truehd", "Profile": "TrueHD + Dolby Atmos", "Channels": 8, "IsDefault": true},
            ]
        }))
        .unwrap();
        assert_eq!(
            item.media_tags(),
            ["4K", "Dolby Vision", "Dolby Atmos", "7.1"]
        );

        let plain: Item = serde_json::from_value(serde_json::json!({
            "Id": "e", "Name": "Ep",
            "MediaStreams": [{"Type": "Video", "Width": 1920, "Height": 1080}, {"Type": "Audio", "Codec": "aac", "Channels": 2}]
        }))
        .unwrap();
        assert!(plain.media_tags().is_empty(), "1080p stereo is not special");
    }
}
