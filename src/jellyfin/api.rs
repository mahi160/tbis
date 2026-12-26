use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Result, bail};
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::http_client::{AsyncBody, HttpClient, Method, Request, Response, http};
use serde::{Deserialize, de::DeserializeOwned};

use crate::language::same_language;

use super::types::{
    ExternalSubtitle, Item, Kind, Library, PlaybackItem, Segment, SegmentKind, Session, Sort,
    StreamInfo, file_index, ticks_to_seconds,
};
use super::{HttpStatus, MAX_JSON, SessionExpired, auth_header, read_json_within, send};

/// Tags needed by `Api::wide_image_url`.
const WIDE_IMAGES: &str = "EnableImageTypes=Primary,Thumb,Backdrop&ImageTypeLimit=1";

/// Tags needed by `Api::poster_url`, shared by every plain item listing.
const POSTER_IMAGES: &str = "EnableImageTypes=Primary&ImageTypeLimit=1";

/// Poster, backdrop and logo tags, for the Modern view's cards and hero.
const HERO_IMAGES: &str = "EnableImageTypes=Primary,Backdrop,Logo&ImageTypeLimit=1";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SegmentDto {
    #[serde(rename = "Type")]
    kind: String,
    start_ticks: i64,
    end_ticks: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct SegmentsResult {
    items: Vec<SegmentDto>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ItemsResult {
    items: Vec<Item>,
    /// How many there are in all, which a page is only part of.
    total_record_count: Option<usize>,
}

/// Items asked for at a time when the whole list is wanted.
const PAGE: usize = 500;

/// `/UserViews` entry: a Library, Live TV, Collections, a playlist folder, ...
#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserView {
    id: String,
    name: String,
    collection_type: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserViewsResult {
    items: Vec<UserView>,
}

impl UserViewsResult {
    /// Movie and Series Libraries only, in server order.
    fn libraries(self) -> Vec<Library> {
        self.items
            .into_iter()
            .filter_map(|view| {
                let kind = match view.collection_type.as_deref()? {
                    "movies" => Kind::Movie,
                    "tvshows" => Kind::Series,
                    _ => return None,
                };
                Some(Library {
                    id: view.id,
                    name: view.name,
                    kind,
                })
            })
            .collect()
    }
}

/// Signed-in client; every request carries the session token.
#[derive(Clone)]
pub struct Api {
    http: Arc<dyn HttpClient>,
    pub(super) session: Session,
    /// Server in use: base of every request and URL; never written to config.
    pub(super) server: String,
    pub(super) device_id: String,
    /// Fired on every 401 so the app can drop the session and return to sign-in.
    expired: UnboundedSender<()>,
    /// The connection's speed in bits per second, and when it was taken.
    pub(super) link: Arc<Mutex<Option<(Instant, u64)>>>,
}

impl Api {
    pub fn new(
        http: Arc<dyn HttpClient>,
        session: Session,
        server: String,
        device_id: String,
        expired: UnboundedSender<()>,
    ) -> Self {
        Self {
            http,
            session,
            server,
            device_id,
            expired,
            link: Arc::default(),
        }
    }

    pub(super) async fn send(&self, request: Request<AsyncBody>) -> Result<Response<AsyncBody>> {
        send(&self.http, request).await.map_err(|err| {
            if let Some(HttpStatus(401)) = err.downcast_ref() {
                // receiver gone means app already left Main; nothing to signal
                let _ = self.expired.unbounded_send(());
                SessionExpired.into()
            } else {
                err
            }
        })
    }

    /// A request for `url` carrying the session token.
    pub(super) fn authorized(&self, url: &str) -> http::request::Builder {
        Request::builder()
            .uri(url)
            .header("Authorization", self.auth_header())
    }

    pub(super) async fn get<T: DeserializeOwned>(&self, path_and_query: &str) -> Result<T> {
        self.get_within(path_and_query, MAX_JSON).await
    }

    /// `get` reading at most `limit` bytes of the answer.
    async fn get_within<T: DeserializeOwned>(&self, path_and_query: &str, limit: u64) -> Result<T> {
        let url = format!("{}{path_and_query}", self.server);
        let request = self.authorized(&url).body(AsyncBody::empty())?;
        read_json_within(self.send(request).await?, limit).await
    }

    /// The items of an item listing.
    async fn get_items(&self, path_and_query: &str) -> Result<Vec<Item>> {
        Ok(self.get::<ItemsResult>(path_and_query).await?.items)
    }

    /// `get_items` for every item of a Library or of the watch history, a page at a
    /// time so that no answer is unbounded. All of them or an error: a list cut short
    /// would look like a smaller Library.
    async fn get_collection(&self, path_and_query: &str) -> Result<Vec<Item>> {
        let mut items = Vec::new();
        let (mut ids, mut start) = (HashSet::new(), 0);
        loop {
            let path = format!("{path_and_query}&StartIndex={start}&Limit={PAGE}");
            let page: ItemsResult = self.get(&path).await?;
            let (sent, before) = (page.items.len(), items.len());
            // one moved between pages comes twice
            items.extend(
                page.items
                    .into_iter()
                    .filter(|item| ids.insert(item.id.clone())),
            );
            start += sent;
            // first: an ignored offset also counts up to the total
            if sent > 0 && items.len() == before {
                bail!("the server repeats a page of the list");
            }
            let complete = match page.total_record_count {
                Some(total) => start >= total,
                // a longer page means the limit was ignored: that was everything
                None => sent != PAGE,
            };
            if sent == 0 || complete {
                return Ok(items);
            }
        }
    }

    pub(super) async fn request(
        &self,
        method: Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<()> {
        self.send(self.json_request(method, path, body)?).await?;
        Ok(())
    }

    pub(super) fn json_request(
        &self,
        method: Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<Request<AsyncBody>> {
        Ok(self
            .authorized(&format!("{}{path}", self.server))
            .method(method)
            .header("Content-Type", "application/json")
            .body(AsyncBody::from(body.to_string()))?)
    }

    /// `Items?...&{extra}`, with the `Fields`/image params every item listing shares.
    async fn items(&self, kind: Kind, extra: &str) -> Result<Vec<Item>> {
        self.items_with(kind, POSTER_IMAGES, extra).await
    }

    /// `items` asking for the image tags `images` names instead of the poster's.
    async fn items_with(&self, kind: Kind, images: &str, extra: &str) -> Result<Vec<Item>> {
        let query = self.items_path(kind, images, extra);
        self.get_items(&query).await
    }

    fn items_path(&self, kind: Kind, images: &str, extra: &str) -> String {
        format!(
            "/Items?userId={}&IncludeItemTypes={}&Recursive=true&Fields=ProductionYear&{images}&{extra}",
            self.session.user_id,
            kind.as_str(),
        )
    }

    pub fn auth_header(&self) -> String {
        auth_header(&self.device_id, Some(&self.session.token))
    }

    /// Intro and credits ranges of one item, by start time.
    pub async fn segments(&self, item_id: &str) -> Result<Vec<Segment>> {
        let path =
            format!("/MediaSegments/{item_id}?includeSegmentTypes=Intro&includeSegmentTypes=Outro");
        let mut segments: Vec<Segment> = self
            .get::<SegmentsResult>(&path)
            .await?
            .items
            .into_iter()
            .filter_map(|dto| {
                let kind = match dto.kind.as_str() {
                    "Intro" => SegmentKind::Intro,
                    "Outro" => SegmentKind::Outro,
                    _ => return None,
                };
                Some(Segment {
                    kind,
                    start: ticks_to_seconds(dto.start_ticks),
                    end: ticks_to_seconds(dto.end_ticks),
                })
            })
            .filter(|segment| segment.end > segment.start)
            .collect();
        segments.sort_by(|a, b| a.start.total_cmp(&b.start));
        Ok(segments)
    }

    /// Sidecar text subtitles mpv can't see in the stream mpv opens (not muxed into
    /// the container), each needing its own `sub-add` once that file is loaded.
    pub fn external_subtitles(&self, item: &PlaybackItem) -> Vec<ExternalSubtitle> {
        let Some(source) = item.source() else {
            return Vec::new();
        };
        let sidecars: Vec<_> = source
            .media_streams
            .iter()
            .filter(|s| s.kind == "Subtitle" && s.is_external)
            .map(|s| ExternalSubtitle {
                url: self.subtitle_url(item, s.index, "srt"),
                title: s.display_title.clone().unwrap_or_default(),
                lang: s.language.clone().unwrap_or_default(),
                is_default: s.is_default,
            })
            .collect();
        sidecars
    }

    /// Subtitle stream `index` of `item` on its own, as `format` (`srt`, `ass` or
    /// `mks`), extracted by the server if embedded.
    // Not the item's `DeliveryUrl` (often absent outright on this generic detail
    // endpoint, unlike PlaybackInfo): it also bakes in the resume position as the
    // subtitle's own zero point, so on a resumed item every cue would land before
    // mpv's real (absolute-timeline) seek target.
    pub fn subtitle_url(&self, item: &PlaybackItem, index: i64, format: &str) -> String {
        format!(
            "{}/Videos/{}/{}/Subtitles/{}/Stream.{format}",
            self.server, item.id, item.id, index
        )
    }

    /// Where to read a subtitle track's lines as SRT: an external track's own URL on
    /// this server, or an embedded text track by its stream index. `None` for image
    /// subtitles, external ones from elsewhere (the request carries the token), and
    /// embedded tracks of a transcode, whose stream indexes are not the file's.
    pub fn subtitle_lines_url(
        &self,
        item: &PlaybackItem,
        external: Option<&str>,
        ff_index: Option<i64>,
        lang: Option<&str>,
    ) -> Option<String> {
        if let Some(url) = external {
            return own_url(&self.server, url).then(|| url.to_owned());
        }
        if !item.stream.route.uses_source_indexes() {
            return None;
        }
        let source = item.source()?;
        let index = embedded_text_subtitle(&source.media_streams, ff_index?, lang)?;
        Some(self.subtitle_url(item, index, "srt"))
    }

    /// Text at `url` on the server, e.g. a subtitle's SRT.
    /// `url` must be on this server: the request carries the access token.
    pub async fn text(&self, url: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes(url).await?).into_owned())
    }

    /// Marks played (a Series: every Episode) or unplayed; either way the server
    /// resets the saved resume position.
    pub async fn set_played(&self, item_id: &str, played: bool) -> Result<()> {
        let path = format!("/Users/{}/PlayedItems/{item_id}", self.session.user_id);
        let method = if played { Method::POST } else { Method::DELETE };
        self.request(method, &path, serde_json::Value::Null).await
    }

    pub async fn set_favorite(&self, item_id: &str, favorite: bool) -> Result<()> {
        let path = format!("/Users/{}/FavoriteItems/{item_id}", self.session.user_id);
        let method = if favorite {
            Method::POST
        } else {
            Method::DELETE
        };
        self.request(method, &path, serde_json::Value::Null).await
    }

    /// Every item of one kind (Movie or Series) from all Libraries, or only `within`.
    pub async fn library(
        &self,
        kind: Kind,
        sort: Sort,
        within: Option<&Library>,
    ) -> Result<Vec<Item>> {
        let query = self.items_path(kind, POSTER_IMAGES, &library_query(kind, sort, within));
        self.get_collection(&query).await
    }

    /// Random items of `kind` (Movies and Series when `None`) that have a backdrop, for
    /// page backdrops.
    pub async fn random_backdrops(&self, kind: Option<Kind>, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/Items?userId={}&IncludeItemTypes={}&Recursive=true&SortBy=Random&ImageTypes=Backdrop&EnableImageTypes=Backdrop&ImageTypeLimit=1&EnableUserData=false&Limit={limit}",
            self.session.user_id,
            kind.map_or("Movie,Series", Kind::as_str),
        );
        self.get_items(&path).await
    }

    /// Ends this token on the server, so a copy of it stops working.
    pub async fn log_out(&self) -> Result<()> {
        let path = "/Sessions/Logout";
        self.request(Method::POST, path, serde_json::Value::Null)
            .await
    }

    /// Every played Movie and Episode (no images), for Watch stats.
    pub async fn played_items(&self) -> Result<Vec<Item>> {
        let path = format!(
            "/Items?userId={}&Recursive=true&IncludeItemTypes=Movie,Episode&Filters=IsPlayed&EnableImages=false&SortBy=SortName",
            self.session.user_id
        );
        self.get_collection(&path).await
    }

    /// Any item with its overview.
    pub async fn item(&self, id: &str) -> Result<Item> {
        self.get(&format!("/Items/{id}?userId={}", self.session.user_id))
            .await
    }

    /// Numbered seasons first, Specials (season 0) last.
    pub async fn seasons(&self, series_id: &str) -> Result<Vec<Item>> {
        let path = format!("/Shows/{series_id}/Seasons?userId={}", self.session.user_id);
        let mut seasons = self.get_items(&path).await?;
        seasons.sort_by_key(|s| match s.index_number {
            Some(0) | None => i32::MAX,
            Some(n) => n,
        });
        Ok(seasons)
    }

    pub async fn episodes(&self, series_id: &str, season_id: &str) -> Result<Vec<Item>> {
        let path = format!(
            "/Shows/{series_id}/Episodes?userId={}&seasonId={season_id}&Fields=Overview&EnableImageTypes=Primary&ImageTypeLimit=1",
            self.session.user_id
        );
        self.get_items(&path).await
    }

    /// Episodes before and after `episode_id` in the server's order, crossing seasons.
    pub async fn adjacent_episodes(
        &self,
        series_id: &str,
        episode_id: &str,
    ) -> Result<(Option<Item>, Option<Item>)> {
        let path = format!(
            "/Shows/{series_id}/Episodes?userId={}&{WIDE_IMAGES}",
            self.session.user_id
        );
        let mut episodes = self.get_items(&path).await?;
        let Some(at) = episodes.iter().position(|e| e.id == episode_id) else {
            return Ok((None, None));
        };
        let next = (at + 1 < episodes.len()).then(|| episodes.remove(at + 1));
        let previous = at.checked_sub(1).map(|ix| episodes.remove(ix));
        Ok((previous, next))
    }

    /// Next unwatched Episode of one Series, if any.
    pub async fn next_up(&self, series_id: &str) -> Result<Option<Item>> {
        let path = format!(
            "/Shows/NextUp?seriesId={series_id}&userId={}&Limit=1",
            self.session.user_id
        );
        Ok(self.get_items(&path).await?.into_iter().next())
    }

    /// Started, unfinished Movies and Episodes, most recent first.
    pub async fn resume(&self, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/UserItems/Resume?userId={}&IncludeItemTypes=Movie,Episode&Limit={limit}&{WIDE_IMAGES}",
            self.session.user_id
        );
        self.get_items(&path).await
    }

    /// Next Episode of every followed Series.
    pub async fn next_up_all(&self, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/Shows/NextUp?userId={}&Limit={limit}&{WIDE_IMAGES}",
            self.session.user_id
        );
        self.get_items(&path).await
    }

    /// Unplayed items of one kind, newest first (Series by newest Episode).
    pub async fn latest_unplayed(&self, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        self.items_with(
            kind,
            // the hero shows these before their full details arrive
            HERO_IMAGES,
            &format!(
                "isPlayed=false&Limit={limit}&{}",
                Sort::DateAdded.query(kind)
            ),
        )
        .await
    }

    /// Movie and Series Libraries, in server order.
    pub async fn libraries(&self) -> Result<Vec<Library>> {
        let path = format!("/UserViews?userId={}", self.session.user_id);
        Ok(self.get::<UserViewsResult>(&path).await?.libraries())
    }

    /// Newest items of one Library, with the tags the hero's backdrop and logo need.
    pub async fn latest_in(&self, library: &Library, limit: usize) -> Result<Vec<Item>> {
        self.items_with(
            library.kind,
            HERO_IMAGES,
            &format!(
                "ParentId={}&Limit={limit}&{}",
                library.id,
                Sort::DateAdded.query(library.kind)
            ),
        )
        .await
    }

    /// Server-side search across all Libraries, one type at a time.
    pub async fn search(&self, term: &str, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        let term: String = url::form_urlencoded::byte_serialize(term.as_bytes()).collect();
        self.items(kind, &format!("searchTerm={term}&Limit={limit}"))
            .await
    }
}

/// Whether `url` is on `server`, so it may carry the access token.
fn own_url(server: &str, url: &str) -> bool {
    url.strip_prefix(server)
        .is_some_and(|rest| rest.starts_with('/'))
}

/// Jellyfin's index of the embedded text subtitle mpv calls `ff_index` (see
/// `file_index`). The track's language, when both sides know it, must agree too, so a
/// mismatch shows no lines rather than another track's.
fn embedded_text_subtitle(
    streams: &[StreamInfo],
    ff_index: i64,
    lang: Option<&str>,
) -> Option<i64> {
    streams
        .iter()
        .find(|s| {
            s.kind == "Subtitle" && !s.is_external && file_index(streams, s.index) == ff_index
        })
        .filter(|s| s.is_text_subtitle_stream)
        .filter(|s| match (s.language.as_deref(), lang) {
            (Some(a), Some(b)) => same_language(a, b),
            _ => true,
        })
        .map(|s| s.index)
}

/// `library`'s filter: `sort`, narrowed to one Library when `within` is set.
fn library_query(kind: Kind, sort: Sort, within: Option<&Library>) -> String {
    match within {
        Some(library) => format!("ParentId={}&{}", library.id, sort.query(kind)),
        None => sort.query(kind).to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::{UserViewsResult, embedded_text_subtitle, library_query, own_url};
    use crate::jellyfin::tests::{Server, api_for, fake_server, scripted_server};
    use crate::jellyfin::types::StreamInfo;
    use crate::jellyfin::{
        Item, Kind, Library, Person, PlaybackItem, Segment, SegmentKind, SessionExpired, Sort,
        TrickplayInfo,
    };
    use gpui_kit::http_client::Method;

    #[test]
    fn subtitle_lines_come_only_from_this_server() {
        let server = "https://jf.example";
        assert!(own_url(
            server,
            "https://jf.example/Videos/1/Subtitles/2/Stream.srt"
        ));
        assert!(!own_url(server, "https://jf.example.evil/x.srt"));
        assert!(!own_url(server, "https://other.example/x.srt"));
        assert!(!own_url(server, "/Users/me/movie.srt"));
    }

    #[test]
    fn embedded_subtitle_matches_index_text_and_language() {
        let streams: Vec<StreamInfo> = serde_json::from_value(serde_json::json!([
            {"Type": "Audio", "Index": 1},
            {"Type": "Subtitle", "Index": 2, "IsTextSubtitleStream": true, "Language": "eng"},
            {"Type": "Subtitle", "Index": 3, "IsTextSubtitleStream": false},
            {"Type": "Subtitle", "Index": 4, "IsTextSubtitleStream": true},
        ]))
        .unwrap();
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("ENG")), Some(2));
        assert_eq!(embedded_text_subtitle(&streams, 2, None), Some(2));
        // mpv and the server may name one language differently
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("en")), Some(2));
        assert_eq!(embedded_text_subtitle(&streams, 4, Some("fre")), Some(4));
        // the indexes disagree on what this track is
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("fre")), None);
        // image subtitles, other kinds and unknown indexes have no lines
        assert_eq!(embedded_text_subtitle(&streams, 3, None), None);
        assert_eq!(embedded_text_subtitle(&streams, 1, None), None);
        assert_eq!(embedded_text_subtitle(&streams, 9, None), None);
    }

    #[test]
    fn subtitle_files_numbered_first_do_not_shift_the_embedded_tracks() {
        let streams: Vec<StreamInfo> = serde_json::from_value(serde_json::json!([
            {"Type": "Subtitle", "Index": 0, "IsExternal": true, "IsTextSubtitleStream": true},
            {"Type": "Video", "Index": 1},
            {"Type": "Subtitle", "Index": 2, "IsTextSubtitleStream": true, "Language": "eng"},
            {"Type": "Subtitle", "Index": 3, "IsTextSubtitleStream": true, "Language": "eng"},
        ]))
        .unwrap();
        // mpv does not count the file beside the video, so the server's 2 is its 1
        assert_eq!(embedded_text_subtitle(&streams, 1, Some("eng")), Some(2));
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("eng")), Some(3));
    }

    #[test]
    fn libraries_keep_movies_and_series_in_server_order() {
        // trimmed from a real /UserViews response
        let views: UserViewsResult = serde_json::from_value(serde_json::json!({"Items": [
            {"Id": "c", "Name": "Collections", "CollectionType": "boxsets"},
            {"Id": "n", "Name": "New", "CollectionType": null},
            {"Id": "tv", "Name": "TV Shows", "CollectionType": "tvshows"},
            {"Id": "l", "Name": "Live TV", "CollectionType": "livetv"},
            {"Id": "m", "Name": "Movies", "CollectionType": "movies"},
        ]}))
        .unwrap();
        let library = |id: &str, name: &str, kind| Library {
            id: id.into(),
            name: name.into(),
            kind,
        };
        assert_eq!(
            views.libraries(),
            [
                library("tv", "TV Shows", Kind::Series),
                library("m", "Movies", Kind::Movie),
            ]
        );
    }

    #[test]
    fn library_query_narrows_to_one_library() {
        let movies = Library {
            id: "m".into(),
            name: "Movies".into(),
            kind: Kind::Movie,
        };
        let sort = Sort::DateAdded.query(Kind::Movie);
        assert_eq!(library_query(Kind::Movie, Sort::DateAdded, None), sort);
        assert_eq!(
            library_query(Kind::Movie, Sort::DateAdded, Some(&movies)),
            format!("ParentId=m&{sort}")
        );
    }

    #[test]
    fn unauthorized_signals_session_expired() {
        let fake = fake_server();
        let server = format!("http://{}", fake.trim_end_matches('/'));
        let (api, mut rx) = api_for(&server);
        let get = |path| futures::executor::block_on(api.get::<serde_json::Value>(path));

        assert!(get("/Expired").unwrap_err().is::<SessionExpired>());
        assert!(matches!(rx.try_recv(), Ok(())), "401 signals expiry");

        assert!(!get("/Missing").unwrap_err().is::<SessionExpired>());
        assert!(rx.try_recv().is_err(), "other failures don't signal");

        let segments = futures::executor::block_on(api.segments("ep1")).unwrap();
        assert_eq!(
            segments,
            [
                Segment {
                    kind: SegmentKind::Intro,
                    start: 30.,
                    end: 90.
                },
                Segment {
                    kind: SegmentKind::Outro,
                    start: 1200.,
                    end: 1300.
                },
            ],
            "Intro/Outro only, sorted, in seconds"
        );
    }

    #[test]
    fn urls_follow_server_in_use() {
        let fake = fake_server();
        let in_use = format!("http://{}", fake.trim_end_matches('/'));
        let (mut api, _expired) = api_for(&in_use);
        // nothing listens here: a request built from the saved address fails
        api.session.server = "http://127.0.0.1:1".into();

        let segments = futures::executor::block_on(api.segments("ep1"));
        assert_eq!(
            segments.unwrap().len(),
            2,
            "requests go to the server in use"
        );

        let item: Item = serde_json::from_value(serde_json::json!({
            "Id": "i", "Name": "Movie",
            "ImageTags": {"Primary": "p"}, "BackdropImageTags": ["b"],
        }))
        .unwrap();
        let person: Person = serde_json::from_value(
            serde_json::json!({"Id": "p1", "Name": "A", "PrimaryImageTag": "t"}),
        )
        .unwrap();
        let mut playback: PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "i",
            "MediaSources": [{"Id": "i", "MediaStreams": [{"Type": "Subtitle", "Index": 2, "IsExternal": true}]}],
        }))
        .unwrap();
        let trickplay: TrickplayInfo = serde_json::from_value(serde_json::json!({
            "Width": 320, "Height": 180, "TileWidth": 10, "TileHeight": 10,
            "ThumbnailCount": 100, "Interval": 10000,
        }))
        .unwrap();

        playback.stream.url = api.direct_url(&playback.id);
        let urls = [
            api.poster_url(&item).unwrap(),
            api.backdrop_url(&item).unwrap(),
            api.wide_image_url(&item).unwrap(),
            api.person_image_url(&person).unwrap(),
            playback.stream.url.clone(),
            api.trickplay_tile_url(&playback, &trickplay, 0),
            api.external_subtitles(&playback)[0].url.clone(),
            api.json_request(Method::POST, "/x", serde_json::Value::Null)
                .unwrap()
                .uri()
                .to_string(),
        ];
        for url in urls {
            assert!(url.starts_with(&format!("{in_use}/")), "{url}");
        }
    }

    /// A server holding `held` items that answers pages of them, reporting a total
    /// when `counted`; it ignores `StartIndex` when `stuck`.
    fn paged_server(held: usize, counted: bool, stuck: bool) -> Server {
        scripted_server(move |request| {
            let asked = |name: &str| {
                let value = request.target.split(name).nth(1).unwrap();
                value.split('&').next().unwrap().parse::<usize>().unwrap()
            };
            let start = if stuck { 0 } else { asked("StartIndex=") };
            let items: Vec<_> = (start..held.min(start + asked("Limit=")))
                .map(|n| serde_json::json!({"Id": n.to_string(), "Name": "x"}))
                .collect();
            let mut body = serde_json::json!({"Items": items});
            if counted {
                body["TotalRecordCount"] = held.into();
            }
            (200, body.to_string())
        })
    }

    #[test]
    fn a_whole_list_is_every_page_of_it_or_an_error() {
        let played = |server: &str| {
            futures::executor::block_on(api_for(server).0.played_items())
                .map(|items| items.into_iter().map(|item| item.id).collect::<Vec<_>>())
        };
        for held in [0, 3, super::PAGE, super::PAGE * 2 + 1] {
            for counted in [true, false] {
                let ids = played(&paged_server(held, counted, false)).unwrap();
                let all: Vec<_> = (0..held).map(|n| n.to_string()).collect();
                assert_eq!(ids, all, "{held} {counted}");
            }
        }
        for counted in [true, false] {
            let stuck = paged_server(super::PAGE * 2, counted, true);
            assert!(played(&stuck).is_err(), "{counted}");
        }
        // the second page failing keeps nothing of the first
        let pages = std::sync::atomic::AtomicUsize::new(0);
        let server = scripted_server(move |_| {
            if pages.fetch_add(1, std::sync::atomic::Ordering::SeqCst) > 0 {
                return (500, String::new());
            }
            let items: Vec<_> = (0..super::PAGE)
                .map(|n| serde_json::json!({"Id": n.to_string(), "Name": "x"}))
                .collect();
            (200, serde_json::json!({"Items": items}).to_string())
        });
        assert!(played(&server).is_err());
    }
}
