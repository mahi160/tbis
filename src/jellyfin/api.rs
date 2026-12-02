use std::sync::Arc;

use anyhow::{Result, anyhow, bail};
use futures::channel::mpsc::UnboundedSender;
use gpui_kit::http_client::{AsyncBody, HttpClient, Method, Request, Response};
use serde::{Deserialize, de::DeserializeOwned};

use super::types::{
    ExternalSubtitle, Item, Kind, Library, MediaStream, OriginalCheck, PlaybackItem, Report,
    Segment, SegmentKind, Session, Sort, Stream, StreamChoice, seconds_to_ticks, ticks_to_seconds,
};
use super::{HttpStatus, SessionExpired, auth_header, read_json, send};

/// Tags needed by `Api::wide_image_url`.
const WIDE_IMAGES: &str = "EnableImageTypes=Primary,Thumb,Backdrop&ImageTypeLimit=1";

/// Tags needed by `Api::poster_url`, shared by every plain item listing.
const POSTER_IMAGES: &str = "EnableImageTypes=Primary&ImageTypeLimit=1";

/// Poster, backdrop and logo tags, for the Modern view's cards and hero.
const HERO_IMAGES: &str = "EnableImageTypes=Primary,Backdrop,Logo&ImageTypeLimit=1";

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct PlaybackInfoResult {
    #[serde(default)]
    media_sources: Vec<NegotiatedSource>,
    play_session_id: Option<String>,
    /// Set when the server refuses: `NotAllowed`, `NoCompatibleStream`, ...
    error_code: Option<String>,
}

impl PlaybackInfoResult {
    /// The offer for source `id` only, never another version; `Err` is the server's
    /// refusal, worded for the Player's error panel.
    fn offer(self, id: &str) -> std::result::Result<(NegotiatedSource, Option<String>), String> {
        if let Some(code) = self.error_code {
            return Err(format!("The server refused playback ({code})"));
        }
        let source = self.media_sources.into_iter().find(|s| s.id == id);
        let source = source.ok_or("The server did not offer this version of the item")?;
        Ok((source, self.play_session_id))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NegotiatedSource {
    id: String,
    #[serde(default)]
    supports_direct_play: bool,
    #[serde(default)]
    supports_direct_stream: bool,
    transcoding_url: Option<String>,
}

/// What mpv can play, for PlaybackInfo negotiation (ported from Photon's profile):
/// anything direct, every HDR range (else the server tonemaps needlessly), subtitles
/// kept as-is, and h264/aac HLS as the transcode target.
fn device_profile(max_bitrate: Option<u64>) -> serde_json::Value {
    let mut profile = original_profile(max_bitrate);
    let ranges = "SDR|HDR10|HDR10Plus|HLG|DOVI|DOVIWithHDR10|DOVIWithHLG|DOVIWithSDR|DOVIWithEL|DOVIWithHDR10Plus|DOVIWithELHDR10Plus";
    let codecs = [
        "h264",
        "hevc",
        "vp8",
        "vp9",
        "av1",
        "mpeg2video",
        "mpeg4",
        "vc1",
    ];
    profile["CodecProfiles"] = codecs
        .map(|codec| {
            serde_json::json!({
                "Type": "Video",
                "Codec": codec,
                "Conditions": [{
                    "Condition": "EqualsAny",
                    "Property": "VideoRangeType",
                    "Value": ranges,
                    "IsRequired": false,
                }],
            })
        })
        .into();
    profile
}

/// Original's profile: every file direct, so only the server's limits and policy can
/// refuse it.
fn original_profile(max_bitrate: Option<u64>) -> serde_json::Value {
    serde_json::json!({
        "Name": "tbis",
        "MaxStreamingBitrate": max_bitrate,
        "DirectPlayProfiles": [{ "Type": "Video" }, { "Type": "Audio" }],
        "TranscodingProfiles": [{
            "Container": "mp4",
            "Type": "Video",
            "VideoCodec": "h264",
            "AudioCodec": "aac,mp3",
            "Protocol": "hls",
            "Context": "Streaming",
            "MaxAudioChannels": "8",
            "MinSegments": 2,
            "BreakOnNonKeyFrames": true,
        }],
        "SubtitleProfiles": [
            { "Format": "srt", "Method": "External" },
            { "Format": "pgssub", "Method": "Embed" },
            { "Format": "dvdsub", "Method": "Embed" },
            { "Format": "dvbsub", "Method": "Embed" },
            { "Format": "ass", "Method": "Embed" },
            { "Format": "ssa", "Method": "Embed" },
        ],
    })
}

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
}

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
    device_id: String,
    /// Fired on every 401 so the app can drop the session and return to sign-in.
    expired: UnboundedSender<()>,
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

    async fn get<T: DeserializeOwned>(&self, path_and_query: &str) -> Result<T> {
        let request = Request::builder()
            .uri(format!("{}{path_and_query}", self.server))
            .header("Authorization", self.auth_header())
            .body(AsyncBody::empty())?;
        read_json(self.send(request).await?).await
    }

    async fn request(&self, method: Method, path: &str, body: serde_json::Value) -> Result<()> {
        self.send(self.json_request(method, path, body)?).await?;
        Ok(())
    }

    fn json_request(
        &self,
        method: Method,
        path: &str,
        body: serde_json::Value,
    ) -> Result<Request<AsyncBody>> {
        Ok(Request::builder()
            .method(method)
            .uri(format!("{}{path}", self.server))
            .header("Content-Type", "application/json")
            .header("Authorization", self.auth_header())
            .body(AsyncBody::from(body.to_string()))?)
    }

    /// `Items?...&{extra}`, with the `Fields`/image params every item listing shares.
    async fn items(&self, kind: Kind, extra: &str) -> Result<Vec<Item>> {
        self.items_with(kind, POSTER_IMAGES, extra).await
    }

    /// `items` asking for the image tags `images` names instead of the poster's.
    async fn items_with(&self, kind: Kind, images: &str, extra: &str) -> Result<Vec<Item>> {
        let query = format!(
            "/Items?userId={}&IncludeItemTypes={}&Recursive=true&Fields=ProductionYear&{images}&{extra}",
            self.session.user_id,
            kind.as_str(),
        );
        Ok(self.get::<ItemsResult>(&query).await?.items)
    }

    pub fn auth_header(&self) -> String {
        auth_header(&self.device_id, Some(&self.session.token))
    }

    /// Play details plus how to stream them: the original file for `Original`, else
    /// whatever the server decides (possibly a transcode).
    pub async fn playback_item(&self, item_id: &str, choice: StreamChoice) -> Result<PlaybackItem> {
        let mut item: PlaybackItem = self
            .get(&format!(
                "/Items/{item_id}?userId={}&Fields=Chapters,Trickplay",
                self.session.user_id
            ))
            .await?;
        if item.source().is_none() {
            bail!("This item has no playable file");
        }
        // Jellyfin's chapters describe the item's own file, not another version
        if !item.is_own_file() {
            item.chapters.clear();
        }
        item.stream = match choice {
            StreamChoice::Original => self.direct_stream(&item),
            StreamChoice::ServerLimits => self.negotiate_stream(&item, None).await?,
            StreamChoice::MaxMbps(mbps) => {
                let bitrate = u64::from(mbps) * 1_000_000;
                self.negotiate_stream(&item, Some(bitrate)).await?
            }
        };
        Ok(item)
    }

    /// Asks the server whether this user may play `item`'s original file the way
    /// Original does, under the server's own limits. Run beside the static stream, so
    /// it never delays the start. `Err`: the server could not be asked.
    pub async fn check_original(&self, item: &PlaybackItem) -> Result<OriginalCheck> {
        let mut body = self.playback_info_body(item, None, original_profile(None));
        // mpv shows every subtitle itself: none may turn into a server burn-in
        body["SubtitleStreamIndex"] = (-1).into();
        let info = match self.playback_info(item, body).await {
            Err(err) if matches!(err.downcast_ref(), Some(HttpStatus(403))) => {
                return Ok(OriginalCheck::Refused("The server denied access".into()));
            }
            info => info?,
        };
        Ok(match info.offer(item.media_source_id()) {
            Err(reason) => OriginalCheck::Refused(reason),
            Ok((source, _)) if source.supports_direct_play => OriginalCheck::Allowed,
            Ok((source, _)) if source.transcoding_url.is_some() => OriginalCheck::NeedsServerRoute,
            Ok(_) => OriginalCheck::Refused("The server offered no way to play this item".into()),
        })
    }

    fn playback_info_body(
        &self,
        item: &PlaybackItem,
        max_bitrate: Option<u64>,
        profile: serde_json::Value,
    ) -> serde_json::Value {
        serde_json::json!({
            "UserId": self.session.user_id,
            "MaxStreamingBitrate": max_bitrate,
            "DeviceProfile": profile,
            // 0, not the resume point: keeps the transcode on the file's own timeline,
            // so mpv's resume seek, progress reports, and sidecar subtitles line up
            "StartTimeTicks": 0,
            "IsPlayback": true,
            "AutoOpenLiveStream": false,
            "MediaSourceId": item.media_source_id(),
        })
    }

    async fn playback_info(
        &self,
        item: &PlaybackItem,
        body: serde_json::Value,
    ) -> Result<PlaybackInfoResult> {
        let path = format!("/Items/{}/PlaybackInfo", item.id);
        let request = self.json_request(Method::POST, &path, body)?;
        read_json(self.send(request).await?).await
    }

    fn direct_stream(&self, item: &PlaybackItem) -> Stream {
        Stream {
            url: format!(
                "{}/Videos/{}/stream?static=true&mediaSourceId={}",
                self.server,
                item.id,
                item.media_source_id()
            ),
            transcode: None,
        }
    }

    /// Asks the server (PlaybackInfo) how to play `item` under `max_bitrate` (`None`:
    /// only its own limits): direct when the source fits, else its HLS transcode.
    async fn negotiate_stream(
        &self,
        item: &PlaybackItem,
        max_bitrate: Option<u64>,
    ) -> Result<Stream> {
        let body = self.playback_info_body(item, max_bitrate, device_profile(max_bitrate));
        let info = self.playback_info(item, body).await?;
        let (source, session) = info.offer(item.media_source_id()).map_err(|e| anyhow!(e))?;
        if source.supports_direct_play || source.supports_direct_stream {
            return Ok(self.direct_stream(item));
        }
        let Some(url) = source.transcoding_url else {
            bail!("Server can't stream this item under the bitrate cap");
        };
        Ok(Stream {
            url: format!("{}{url}", self.server),
            transcode: Some(session.unwrap_or_default()),
        })
    }

    /// Ends the server's ffmpeg job for a transcode; Stopped alone may leave it running.
    async fn stop_transcode(&self, play_session_id: &str) -> Result<()> {
        let path = format!(
            "/Videos/ActiveEncodings?deviceId={}&playSessionId={play_session_id}",
            self.device_id
        );
        self.request(Method::DELETE, &path, serde_json::Value::Null)
            .await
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
        source
            .media_streams
            .iter()
            .filter(|s| s.kind == "Subtitle" && s.is_external)
            .map(|s| ExternalSubtitle {
                url: self.subtitle_srt_url(item, s.index),
                title: s.display_title.clone().unwrap_or_default(),
                lang: s.language.clone().unwrap_or_default(),
                is_default: s.is_default,
            })
            .collect()
    }

    /// Subtitle stream `index` of `item` as SRT, extracted by the server if embedded.
    // Not the item's `DeliveryUrl` (often absent outright on this generic detail
    // endpoint, unlike PlaybackInfo): it also bakes in the resume position as the
    // subtitle's own zero point, so on a resumed item every cue would land before
    // mpv's real (absolute-timeline) seek target.
    fn subtitle_srt_url(&self, item: &PlaybackItem, index: i64) -> String {
        format!(
            "{}/Videos/{}/{}/Subtitles/{}/Stream.srt",
            self.server,
            item.id,
            item.media_source_id(),
            index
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
        // non-transcodes are `static=true`: the file's own bytes, not a remux
        if item.stream.transcode.is_some() {
            return None;
        }
        let source = item.source()?;
        let index = embedded_text_subtitle(&source.media_streams, ff_index?, lang)?;
        Some(self.subtitle_srt_url(item, index))
    }

    /// Text at `url` on the server, e.g. a subtitle's SRT.
    /// `url` must be on this server: the request carries the access token.
    pub async fn text(&self, url: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&self.bytes(url).await?).into_owned())
    }

    pub async fn report(
        &self,
        report: Report,
        item: &PlaybackItem,
        play_session_id: &str,
        seconds: f64,
        paused: bool,
    ) -> Result<()> {
        let path = match report {
            Report::Start => "/Sessions/Playing",
            Report::Progress => "/Sessions/Playing/Progress",
            Report::Stopped => "/Sessions/Playing/Stopped",
        };
        // a transcode's reports must carry the server's own session to reach its job
        let session = item.stream.transcode.as_deref().unwrap_or(play_session_id);
        let body = serde_json::json!({
            "ItemId": item.id,
            "MediaSourceId": item.media_source_id(),
            "PlaySessionId": session,
            "PositionTicks": seconds_to_ticks(seconds),
            "IsPaused": paused,
            "PlayMethod": if item.stream.transcode.is_some() { "Transcode" } else { "DirectPlay" },
            "CanSeek": true,
        });
        let reported = self.request(Method::POST, path, body).await;
        if let (Report::Stopped, Some(session)) = (report, &item.stream.transcode) {
            // Stopped alone does not end the server's ffmpeg job, even when it fails.
            let stopped = self.stop_transcode(session).await;
            return reported.and(stopped);
        }
        reported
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
        self.items(kind, &library_query(kind, sort, within)).await
    }

    /// Random items of `kind` (Movies and Series when `None`) that have a backdrop, for
    /// page backdrops.
    pub async fn random_backdrops(&self, kind: Option<Kind>, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/Items?userId={}&IncludeItemTypes={}&Recursive=true&SortBy=Random&ImageTypes=Backdrop&EnableImageTypes=Backdrop&ImageTypeLimit=1&EnableUserData=false&Limit={limit}",
            self.session.user_id,
            kind.map_or("Movie,Series", Kind::as_str),
        );
        Ok(self.get::<ItemsResult>(&path).await?.items)
    }

    /// Every played Movie and Episode (no images), for Watch stats.
    pub async fn played_items(&self) -> Result<Vec<Item>> {
        let path = format!(
            "/Items?userId={}&Recursive=true&IncludeItemTypes=Movie,Episode&Filters=IsPlayed&EnableImages=false",
            self.session.user_id
        );
        Ok(self.get::<ItemsResult>(&path).await?.items)
    }

    /// Any item with its overview.
    pub async fn item(&self, id: &str) -> Result<Item> {
        self.get(&format!("/Items/{id}?userId={}", self.session.user_id))
            .await
    }

    /// Numbered seasons first, Specials (season 0) last.
    pub async fn seasons(&self, series_id: &str) -> Result<Vec<Item>> {
        let path = format!("/Shows/{series_id}/Seasons?userId={}", self.session.user_id);
        let mut seasons = self.get::<ItemsResult>(&path).await?.items;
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
        Ok(self.get::<ItemsResult>(&path).await?.items)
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
        let mut episodes = self.get::<ItemsResult>(&path).await?.items;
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
        Ok(self
            .get::<ItemsResult>(&path)
            .await?
            .items
            .into_iter()
            .next())
    }

    /// Started, unfinished Movies and Episodes, most recent first.
    pub async fn resume(&self, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/UserItems/Resume?userId={}&IncludeItemTypes=Movie,Episode&Limit={limit}&{WIDE_IMAGES}",
            self.session.user_id
        );
        Ok(self.get::<ItemsResult>(&path).await?.items)
    }

    /// Next Episode of every followed Series.
    pub async fn next_up_all(&self, limit: usize) -> Result<Vec<Item>> {
        let path = format!(
            "/Shows/NextUp?userId={}&Limit={limit}&{WIDE_IMAGES}",
            self.session.user_id
        );
        Ok(self.get::<ItemsResult>(&path).await?.items)
    }

    /// Unplayed items of one kind, newest first (Series by newest Episode).
    pub async fn latest_unplayed(&self, kind: Kind, limit: usize) -> Result<Vec<Item>> {
        self.items(
            kind,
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

/// Jellyfin's index of the embedded text subtitle mpv calls `ff_index`. Both read the
/// container's stream order; the track's language, when both sides know it, must
/// agree too, so a mismatch shows no lines rather than another track's.
fn embedded_text_subtitle(
    streams: &[MediaStream],
    ff_index: i64,
    lang: Option<&str>,
) -> Option<i64> {
    streams
        .iter()
        .find(|s| s.kind == "Subtitle" && !s.is_external && s.index == ff_index)
        .filter(|s| s.is_text_subtitle_stream)
        .filter(|s| match (s.language.as_deref(), lang) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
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
    use super::{Api, UserViewsResult, embedded_text_subtitle, library_query, own_url};
    use crate::jellyfin::tests::fake_server;
    use crate::jellyfin::types::MediaStream;
    use crate::jellyfin::{
        Item, Kind, Library, OriginalCheck, Person, PlaybackItem, Segment, SegmentKind, Session,
        SessionExpired, Sort, StreamChoice, TrickplayInfo,
    };
    use gpui_kit::http_client::Method;
    use std::sync::Arc;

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
        let streams: Vec<MediaStream> = serde_json::from_value(serde_json::json!([
            {"Type": "Audio", "Index": 1},
            {"Type": "Subtitle", "Index": 2, "IsTextSubtitleStream": true, "Language": "eng"},
            {"Type": "Subtitle", "Index": 3, "IsTextSubtitleStream": false},
            {"Type": "Subtitle", "Index": 4, "IsTextSubtitleStream": true},
        ]))
        .unwrap();
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("ENG")), Some(2));
        assert_eq!(embedded_text_subtitle(&streams, 2, None), Some(2));
        assert_eq!(embedded_text_subtitle(&streams, 4, Some("fre")), Some(4));
        // the indexes disagree on what this track is
        assert_eq!(embedded_text_subtitle(&streams, 2, Some("fre")), None);
        // image subtitles, other kinds and unknown indexes have no lines
        assert_eq!(embedded_text_subtitle(&streams, 3, None), None);
        assert_eq!(embedded_text_subtitle(&streams, 1, None), None);
        assert_eq!(embedded_text_subtitle(&streams, 9, None), None);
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

    /// A server answering each request with the next of `responses` (status, JSON
    /// body), and the requests it got (first line, then body).
    fn scripted_api(
        responses: Vec<(u16, serde_json::Value)>,
    ) -> (Api, std::sync::mpsc::Receiver<(String, String)>) {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let server = format!("http://{}", listener.local_addr().unwrap());
        let (requests_tx, requests_rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for (status, body) in responses {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                let mut buf = [0; 65536];
                // headers, then as much body as Content-Length announces
                let (head, body_len) = loop {
                    let n = stream.read(&mut buf).unwrap();
                    request.extend_from_slice(&buf[..n]);
                    let text = String::from_utf8_lossy(&request).to_string();
                    if let Some(end) = text.find("\r\n\r\n") {
                        let len = text[..end]
                            .lines()
                            .find_map(|l| {
                                l.to_ascii_lowercase()
                                    .strip_prefix("content-length:")
                                    .map(|v| v.trim().parse::<usize>().unwrap())
                            })
                            .unwrap_or(0);
                        break (end + 4, len);
                    }
                };
                while request.len() < head + body_len {
                    let n = stream.read(&mut buf).unwrap();
                    request.extend_from_slice(&buf[..n]);
                }
                let text = String::from_utf8_lossy(&request);
                let line = text.lines().next().unwrap().to_string();
                requests_tx.send((line, text[head..].to_string())).unwrap();
                let body = if body.is_null() {
                    String::new()
                } else {
                    body.to_string()
                };
                write!(
                    stream,
                    "HTTP/1.1 {status} Test\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
                .unwrap();
            }
        });
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: server.clone(),
            user_id: "user".into(),
            user_name: "test".into(),
            token: "test-token".into(),
        };
        let api = Api::new(
            Arc::new(reqwest_client::ReqwestClient::new()),
            session,
            server,
            "device".into(),
            tx,
        );
        (api, requests_rx)
    }

    fn next_request(requests: &std::sync::mpsc::Receiver<(String, String)>) -> (String, String) {
        requests
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
    }

    /// `/Items` answer for item `i` with these source ids and one chapter.
    fn item_json(sources: &[&str]) -> serde_json::Value {
        let sources: Vec<_> = sources
            .iter()
            .map(|id| serde_json::json!({"Id": id, "MediaStreams": [{"Type": "Subtitle", "Index": 3, "IsExternal": true}]}))
            .collect();
        serde_json::json!({
            "Id": "i",
            "MediaSources": sources,
            "Chapters": [{"Name": "Start", "StartPositionTicks": 0}],
        })
    }

    #[test]
    fn original_streams_the_items_own_file_with_no_playback_info() {
        // the server lists another version first; the item's own file still plays
        let (api, requests) = scripted_api(vec![(200, item_json(&["other", "i"]))]);
        let item =
            futures::executor::block_on(api.playback_item("i", StreamChoice::Original)).unwrap();
        assert!(next_request(&requests).0.starts_with("GET /Items/i?"));
        assert!(requests.try_recv().is_err(), "one request: no PlaybackInfo");
        assert!(
            item.stream
                .url
                .ends_with("/Videos/i/stream?static=true&mediaSourceId=i")
        );
        assert_eq!(item.stream.transcode, None);
        assert_eq!(item.chapters.len(), 1);
        assert!(
            api.external_subtitles(&item)[0]
                .url
                .contains("/Videos/i/i/Subtitles/3/")
        );
    }

    #[test]
    fn another_version_plays_without_the_items_chapters_and_no_version_does_not_play() {
        let (api, _requests) = scripted_api(vec![(200, item_json(&["v2"])), (200, item_json(&[]))]);
        let item =
            futures::executor::block_on(api.playback_item("i", StreamChoice::Original)).unwrap();
        assert_eq!(item.media_source_id(), "v2");
        assert!(item.stream.url.ends_with("mediaSourceId=v2"));
        assert!(
            item.chapters.is_empty(),
            "chapters belong to the item's own file"
        );

        let none = futures::executor::block_on(api.playback_item("i", StreamChoice::Original));
        assert!(none.is_err());
    }

    #[test]
    fn a_cap_plays_only_what_the_server_offers_for_the_chosen_version() {
        let offer = |id: &str| serde_json::json!({"MediaSources": [{"Id": id, "TranscodingUrl": "/videos/x/master.m3u8"}], "PlaySessionId": "ps"});
        let (api, requests) = scripted_api(vec![
            (200, item_json(&["i"])),
            (200, offer("other")),
            (200, item_json(&["i"])),
            (200, offer("i")),
        ]);
        let cap = StreamChoice::MaxMbps(8);
        assert!(futures::executor::block_on(api.playback_item("i", cap)).is_err());
        next_request(&requests);
        let (line, body) = next_request(&requests);
        assert_eq!(line, "POST /Items/i/PlaybackInfo HTTP/1.1");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["MediaSourceId"], "i");
        assert_eq!(body["MaxStreamingBitrate"], 8_000_000);

        let item = futures::executor::block_on(api.playback_item("i", cap)).unwrap();
        assert!(item.stream.url.ends_with("/videos/x/master.m3u8"));
        assert_eq!(item.stream.transcode.as_deref(), Some("ps"));
    }

    #[test]
    fn original_check_reports_the_servers_verdict_on_the_chosen_version() {
        let offer = |source: serde_json::Value| serde_json::json!({"MediaSources": [source]});
        let cases = [
            (
                200,
                offer(serde_json::json!({"Id": "i", "SupportsDirectPlay": true})),
                OriginalCheck::Allowed,
            ),
            (
                200,
                offer(serde_json::json!({"Id": "i", "TranscodingUrl": "/t.m3u8"})),
                OriginalCheck::NeedsServerRoute,
            ),
            (
                200,
                offer(serde_json::json!({"Id": "other", "SupportsDirectPlay": true})),
                OriginalCheck::Refused("The server did not offer this version of the item".into()),
            ),
            (
                200,
                serde_json::json!({"MediaSources": [], "ErrorCode": "NotAllowed"}),
                OriginalCheck::Refused("The server refused playback (NotAllowed)".into()),
            ),
            (
                403,
                serde_json::Value::Null,
                OriginalCheck::Refused("The server denied access".into()),
            ),
            (
                200,
                offer(serde_json::json!({"Id": "i"})),
                OriginalCheck::Refused("The server offered no way to play this item".into()),
            ),
        ];
        let item: PlaybackItem = serde_json::from_value(item_json(&["other", "i"])).unwrap();
        let (api, requests) = scripted_api(cases.iter().map(|(s, b, _)| (*s, b.clone())).collect());
        for (_, _, expected) in cases {
            let check = futures::executor::block_on(api.check_original(&item)).unwrap();
            assert_eq!(check, expected);
            let (line, body) = next_request(&requests);
            assert_eq!(line, "POST /Items/i/PlaybackInfo HTTP/1.1");
            let body: serde_json::Value = serde_json::from_str(&body).unwrap();
            assert_eq!(body["MediaSourceId"], "i");
            assert_eq!(body["MaxStreamingBitrate"], serde_json::Value::Null);
            // only limits and policy may refuse: no codec or HDR conditions
            assert_eq!(
                body["DeviceProfile"]["CodecProfiles"],
                serde_json::Value::Null
            );
        }
    }

    #[test]
    fn stopped_transcodes_are_deleted_even_when_the_report_fails() {
        for (reported, stopped) in [(500, 204), (204, 500), (204, 204)] {
            let (api, requests) = scripted_api(vec![
                (reported, serde_json::Value::Null),
                (stopped, serde_json::Value::Null),
            ]);
            let mut item: PlaybackItem =
                serde_json::from_value(serde_json::json!({"Id": "item"})).unwrap();
            item.stream.transcode = Some("transcode-session".into());
            let result = futures::executor::block_on(api.report(
                crate::jellyfin::Report::Stopped,
                &item,
                "fallback-session",
                12.,
                false,
            ));
            assert_eq!(result.is_ok(), reported == 204 && stopped == 204);
            assert_eq!(
                next_request(&requests).0,
                "POST /Sessions/Playing/Stopped HTTP/1.1"
            );
            assert_eq!(
                next_request(&requests).0,
                "DELETE /Videos/ActiveEncodings?deviceId=device&playSessionId=transcode-session HTTP/1.1"
            );
            if reported == 500 {
                assert_eq!(
                    result
                        .unwrap_err()
                        .downcast_ref::<super::HttpStatus>()
                        .unwrap()
                        .0,
                    500
                );
            }
        }
    }

    #[test]
    fn unauthorized_signals_session_expired() {
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            server: format!("http://{}", fake_server().trim_end_matches('/')),
            user_id: "u1".into(),
            user_name: "mahi".into(),
            token: "tok".into(),
        };
        let http = Arc::new(reqwest_client::ReqwestClient::new());
        let server = session.server.clone();
        let api = Api::new(http, session, server, "dev".into(), tx);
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
        let (tx, _rx) = futures::channel::mpsc::unbounded();
        let session = Session {
            // nothing listens here: a request built from the saved address fails
            server: "http://127.0.0.1:1".into(),
            user_id: "u1".into(),
            user_name: "mahi".into(),
            token: "tok".into(),
        };
        let in_use = format!("http://{}", fake_server().trim_end_matches('/'));
        let http = Arc::new(reqwest_client::ReqwestClient::new());
        let api = Api::new(http, session, in_use.clone(), "dev".into(), tx);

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
        let playback: PlaybackItem = serde_json::from_value(serde_json::json!({
            "Id": "i",
            "MediaSources": [{"Id": "m", "MediaStreams": [{"Type": "Subtitle", "Index": 2, "IsExternal": true}]}],
        }))
        .unwrap();
        let trickplay: TrickplayInfo = serde_json::from_value(serde_json::json!({
            "Width": 320, "Height": 180, "TileWidth": 10, "TileHeight": 10,
            "ThumbnailCount": 100, "Interval": 10000,
        }))
        .unwrap();

        let urls = [
            api.poster_url(&item).unwrap(),
            api.backdrop_url(&item).unwrap(),
            api.wide_image_url(&item).unwrap(),
            api.person_image_url(&person).unwrap(),
            api.direct_stream(&playback).url,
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
}
