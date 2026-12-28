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
    pub(super) media_streams: Vec<StreamInfo>,
    /// unverified: assumes the server always sends `Type`; falls back to `Kind::Other`
    /// when it's missing or not one of the kinds this app knows about (e.g. Season).
    #[serde(rename = "Type", default)]
    pub kind: Kind,
}

impl Item {
    /// The server's length for the item, 0 when it has none.
    pub fn runtime_seconds(&self) -> f64 {
        self.run_time_ticks.map_or(0., ticks_to_seconds)
    }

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

    /// Whether the backdrop is the item's own art, not one borrowed from its Series.
    pub fn has_own_backdrop(&self) -> bool {
        !self.backdrop_image_tags.is_empty()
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
    pub(super) codec: Option<String>,
    pub(super) profile: Option<String>,
    pub(super) display_title: Option<String>,
    pub(super) width: Option<i32>,
    pub(super) height: Option<i32>,
    pub(super) channels: Option<i32>,
    pub(super) video_range: Option<String>,
    pub(super) video_range_type: Option<String>,
    #[serde(default)]
    pub(super) is_default: bool,
    /// Text (SRT, ASS, ...) rather than image (PGS, VobSub) subtitles.
    #[serde(default)]
    pub(super) is_text_subtitle_stream: bool,
    /// The server will serve this subtitle on its own.
    #[serde(default)]
    pub(super) supports_external_stream: bool,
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

/// Looks up the latest data pushed for an id. A big sync patches long lists, so its
/// changes are indexed once; the usual single push is compared directly.
fn latest<'a>(changes: &'a [UserDataChange]) -> impl Fn(&str) -> Option<&'a UserData> {
    let index: HashMap<&str, &UserData> = match changes {
        [_] => HashMap::new(),
        _ => changes
            .iter()
            .map(|change| (change.item_id.as_str(), &change.data))
            .collect(),
    };
    move |id| match changes {
        [only] => (only.item_id == id).then_some(&only.data),
        _ => index.get(id).copied(),
    }
}

/// The data `item` should change to: the latest pushed for it, unless it already has that.
fn newer<'a>(item: &Item, latest: &impl Fn(&str) -> Option<&'a UserData>) -> Option<&'a UserData> {
    latest(&item.id).filter(|data| **data != item.user_data)
}

/// Copies pushed user data onto matching items; true when any changed, so the caller re-renders.
pub fn apply_user_data(items: &mut [Item], changes: &[UserDataChange]) -> bool {
    let latest = latest(changes);
    let mut changed = false;
    for item in items {
        if let Some(data) = newer(item, &latest) {
            item.user_data = data.clone();
            changed = true;
        }
    }
    changed
}

/// [`apply_user_data`] for items shared with the cards that draw them: only a changed
/// one is cloned.
pub fn apply_user_data_shared(items: &mut [Rc<Item>], changes: &[UserDataChange]) -> bool {
    let latest = latest(changes);
    let mut changed = false;
    for item in items {
        if let Some(data) = newer(item, &latest) {
            Rc::make_mut(item).user_data = data.clone();
            changed = true;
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
    pub(super) media_attachments: Vec<Attachment>,
}

/// A file carried inside the video's container.
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
pub(super) struct Attachment {
    mime_type: Option<String>,
}

impl Attachment {
    pub(super) fn is_font(&self) -> bool {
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
        assert!(!apply_user_data(&mut items, std::slice::from_ref(&change)));
        // two pushes for one item in a batch: the later one stands
        let mut later = change.clone();
        later.data.played = false;
        assert!(apply_user_data(&mut items, &[change, later]));
        assert!(!items[0].user_data.played);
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
}
