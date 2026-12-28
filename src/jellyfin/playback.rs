//! Playback negotiation (PlaybackInfo) and play reports: which route the server
//! approves for an item's own file, and how that play is reported and torn down.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow, bail};
use futures::{AsyncReadExt as _, FutureExt as _};
use gpui_kit::http_client::{AsyncBody, Method};
use serde::Deserialize;

use super::api::Api;
use super::types::{
    Conversion, PlaybackItem, Report, Route, Stream, normalize_id, seconds_to_ticks,
};
use super::{Picks, read_json};
use crate::config::Cap;

/// The limits Auto chooses among, in Mbps, highest first.
const STEPS: [u32; 5] = [40, 20, 10, 4, 2];
/// How long a measured connection speed is trusted.
const LINK_KNOWN_FOR: Duration = Duration::from_secs(600);
/// How long a connection is measured for, at most: it delays the start.
const PROBE: Duration = Duration::from_millis(1500);

/// The limit for a file of `file` bits per second over a connection of `link`: none when
/// the file fits with room to spare, else the highest step using at most four fifths.
fn fitting(file: u64, link: u64) -> Option<u32> {
    if file.saturating_mul(13) / 10 <= link {
        return None;
    }
    let usable = link / 5 * 4;
    let fits = |mbps: &u32| u64::from(*mbps) * 1_000_000 <= usable;
    Some(STEPS.into_iter().find(fits).unwrap_or(STEPS[4]))
}

/// The next of Auto's limits under `bits` per second, if any is.
pub fn step_below(bits: u64) -> Option<u32> {
    STEPS
        .into_iter()
        .find(|mbps| u64::from(*mbps) * 1_000_000 < bits)
}

/// PlaybackInfo's request for `item_id` under a cap of `bitrate` bits per second. With
/// none only the original file, or a server route that copies its video, will do; under
/// one the server may convert anything to fit, and `picks` names the streams that
/// conversion should carry.
fn playback_info_request(
    bitrate: Option<u64>,
    user_id: &str,
    item_id: &str,
    picks: Picks,
) -> serde_json::Value {
    let mut body = serde_json::json!({
        "UserId": user_id,
        "MaxStreamingBitrate": bitrate,
        "DeviceProfile": device_profile(bitrate),
        // 0, not the resume point: keeps the transcode on the file's own timeline,
        // so mpv's resume seek, progress reports, and sidecar subtitles line up
        "StartTimeTicks": 0,
        "IsPlayback": true,
        "AutoOpenLiveStream": false,
        "MediaSourceId": item_id,
    });
    if bitrate.is_none() {
        // mpv handles subtitles locally; they need not force conversion.
        body["SubtitleStreamIndex"] = (-1).into();
    } else {
        if let Some(audio) = picks.audio {
            body["AudioStreamIndex"] = audio.into();
        }
        body["SubtitleStreamIndex"] = picks.subtitle.unwrap_or(-1).into();
        // text tracks too: a conversion carries no subtitle tracks of its own
        body["AlwaysBurnInSubtitleWhenTranscoding"] = true.into();
    }
    body
}

/// What mpv can play (ported from Photon's profile): anything direct, subtitles
/// kept as-is, and h264/aac HLS as the transcode target. Capped also accepts every
/// HDR range, else the server tonemaps needlessly; Original leaves only the
/// server's limits and policy able to refuse the file.
fn device_profile(bitrate: Option<u64>) -> serde_json::Value {
    let mut profile = serde_json::json!({
        "Name": "tbis",
        "MaxStreamingBitrate": bitrate,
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
    });
    if bitrate.is_some() {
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
    }
    profile
}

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
    /// The offer for source `id` only, never another version, and the server's
    /// session if it named one; `Err` is its refusal, worded for the Player's error panel.
    fn offer(self, id: &str) -> Result<(NegotiatedSource, Option<String>)> {
        if let Some(code) = self.error_code {
            bail!("The server refused playback ({code})");
        }
        let source = self.media_sources.into_iter().find(|s| s.id == id);
        let source =
            source.ok_or_else(|| anyhow!("The server did not offer this version of the item"))?;
        Ok((
            source,
            self.play_session_id.filter(|id| !id.trim().is_empty()),
        ))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct NegotiatedSource {
    id: String,
    #[serde(default)]
    supports_direct_play: bool,
    transcoding_url: Option<String>,
}

impl Api {
    /// Play details and an approved route for the item's own file. `Cap::Original` sets
    /// no client bitrate cap. Under a cap, `picks` chooses the streams a conversion
    /// should carry: it holds one audio track, and its subtitle is drawn in.
    pub async fn playback_item(
        &self,
        item_id: &str,
        cap: Cap,
        picks: impl FnOnce(&PlaybackItem) -> Picks,
    ) -> Result<PlaybackItem> {
        let mut item: PlaybackItem = self
            .get(&format!(
                "/Items/{item_id}?userId={}&Fields=Chapters,Trickplay",
                self.session.user_id
            ))
            .await?;
        if item.id != item_id || item.source().is_none() {
            bail!("The requested version of this item is unavailable");
        }
        let max_mbps = match cap {
            Cap::Original => None,
            Cap::Auto => self.auto_cap(item.bitrate()).await,
            Cap::Mbps(mbps) => Some(mbps),
        };
        let picks = max_mbps.map(|_| picks(&item)).unwrap_or_default();
        item.stream = self.negotiate_stream(&item.id, max_mbps, picks).await?;
        item.stream.cap = max_mbps;
        Ok(item)
    }

    /// Auto's limit for a file of `file` bits per second. Unknown, or a connection that
    /// cannot be measured, plays the original.
    async fn auto_cap(&self, file: Option<u64>) -> Option<u32> {
        let file = file?;
        let known = (self.link.lock().ok()?)
            .filter(|(at, _)| at.elapsed() < LINK_KNOWN_FOR)
            .map(|(_, link)| link);
        let link = match known {
            Some(link) => link,
            None => match self.measure_link().await {
                Ok(link) => {
                    self.remember_link(link);
                    link
                }
                Err(err) => {
                    crate::log::write(&format!("connection speed test failed: {err}"));
                    return None;
                }
            },
        };
        fitting(file, link)
    }

    /// Bits per second the server's test download arrives at. `PROBE` bounds all of it:
    /// a server or body that stalls must not hold playback back.
    async fn measure_link(&self) -> Result<u64> {
        let url = format!("{}/Playback/BitrateTest?Size=8000000", self.server);
        let request = self.authorized(&url).body(AsyncBody::empty())?;
        // the timer runs on reqwest's Tokio runtime, whichever executor polls it
        let mut deadline = {
            let _runtime = reqwest_client::runtime().enter();
            std::pin::pin!(tokio::time::sleep(PROBE).fuse())
        };
        let mut total = 0;
        // the speed is the body's: waiting for headers is not part of it
        let mut start = Instant::now();
        let download = async {
            let mut body = self.send(request).await?.into_body();
            let mut buffer = vec![0; 64 << 10];
            start = Instant::now();
            loop {
                match body.read(&mut buffer).await? {
                    0 => return anyhow::Ok(()),
                    read => total += read,
                }
            }
        };
        futures::select_biased! {
            _ = deadline => {}
            result = std::pin::pin!(download.fuse()) => result?,
        }
        // nothing arrived: no speed to remember
        if total == 0 {
            bail!("the speed test download was empty");
        }
        let seconds = start.elapsed().as_secs_f64().max(0.001);
        Ok((total as f64 * 8. / seconds) as u64)
    }

    fn remember_link(&self, link: u64) {
        if let Ok(mut known) = self.link.lock() {
            *known = Some((Instant::now(), link));
        }
    }

    /// Playback stalled above `mbps`: Auto starts no higher for a while.
    pub fn assume_link(&self, mbps: u32) {
        // the speed at which `mbps` is what `fitting` picks
        self.remember_link(u64::from(mbps) * 1_250_000);
    }

    /// Asks the server (PlaybackInfo) how to play `item_id` under `max_mbps`: the file
    /// itself when the server allows it, else the server route it offers.
    async fn negotiate_stream(
        &self,
        item_id: &str,
        max_mbps: Option<u32>,
        picks: Picks,
    ) -> Result<Stream> {
        let bitrate = max_mbps.map(|mbps| u64::from(mbps) * 1_000_000);
        let body = playback_info_request(bitrate, &self.session.user_id, item_id, picks);
        let path = format!("/Items/{item_id}/PlaybackInfo");
        let request = self.json_request(Method::POST, &path, body)?;
        let info: PlaybackInfoResult = read_json(self.send(request).await?).await?;
        let (source, session) = info.offer(item_id)?;
        if source.supports_direct_play {
            return Ok(Stream {
                url: self.direct_url(item_id),
                session_id: session.unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()),
                route: Route::DirectPlay,
                drawn: None,
                audio: None,
                cap: None,
            });
        }
        let session =
            session.ok_or_else(|| anyhow!("The server did not provide a playback session"))?;
        let path = source
            .transcoding_url
            .ok_or_else(|| anyhow!("The server did not offer a valid playback URL"))?;
        let expected = Expected {
            item_id,
            session: &session,
            device_id: &self.device_id,
        };
        let url = expected.check(&self.server, &path)?;
        let query = query(&url)?;
        let conversion = conversion(&query, url.path(), bitrate.is_none())?;
        let audio = bitrate.and_then(|_| {
            let named = query.get("audiostreamindex").and_then(|i| i.parse().ok());
            named.or(picks.audio)
        });
        Ok(Stream {
            url: url.into(),
            session_id: session,
            route: Route::Server(conversion),
            drawn: bitrate.map(|_| picks.subtitle),
            audio,
            cap: None,
        })
    }

    /// The item's own file, byte for byte.
    pub(super) fn direct_url(&self, item_id: &str) -> String {
        format!(
            "{}/Videos/{item_id}/stream?static=true&mediaSourceId={item_id}",
            self.server
        )
    }

    /// Ends the server's ffmpeg job for a server route; Stopped alone may leave it running.
    pub async fn stop_encoder(&self, item: &PlaybackItem) -> Result<()> {
        if !item.stream.route.has_encoder() {
            return Ok(());
        }
        let session: String =
            url::form_urlencoded::byte_serialize(item.stream.session_id.as_bytes()).collect();
        let path = format!(
            "/Videos/ActiveEncodings?deviceId={}&playSessionId={session}",
            self.device_id
        );
        self.request(Method::DELETE, &path, serde_json::Value::Null)
            .await
    }

    /// Reports a play's progress; Stopped also ends its server job.
    pub async fn report(
        &self,
        report: Report,
        item: &PlaybackItem,
        seconds: f64,
        paused: bool,
    ) -> Result<()> {
        let path = match report {
            Report::Start => "/Sessions/Playing",
            Report::Progress => "/Sessions/Playing/Progress",
            Report::Stopped => "/Sessions/Playing/Stopped",
        };
        let body = serde_json::json!({
            "ItemId": item.id,
            "MediaSourceId": item.id,
            "PlaySessionId": item.stream.session_id,
            "PositionTicks": seconds_to_ticks(seconds),
            "IsPaused": paused,
            "PlayMethod": item.stream.route.play_method(),
            "CanSeek": true,
        });
        let reported = self.request(Method::POST, path, body);
        if let Report::Stopped = report {
            // Stopped alone may not end the server's job, even when it fails. Sent
            // together: Stopped can take seconds, and a quit doesn't wait that long.
            let (reported, stopped) = futures::join!(reported, self.stop_encoder(item));
            return reported.and(stopped);
        }
        reported.await
    }
}

/// What a server playback URL must name to be the offer approved for this play.
struct Expected<'a> {
    item_id: &'a str,
    session: &'a str,
    device_id: &'a str,
}

impl Expected<'_> {
    /// `path` as a URL on `server`, if it is this item's video endpoint for this source,
    /// session and device.
    fn check(&self, server: &str, path: &str) -> Result<url::Url> {
        if !path.starts_with('/')
            || path.starts_with("//")
            || path.contains('\\')
            || path.chars().any(char::is_control)
        {
            bail!("The server did not offer a valid playback URL");
        }
        let route = path.split('?').next().unwrap_or_default();
        let parts: Vec<_> = route.split('/').collect();
        if !matches!(parts.as_slice(), ["", kind, id, endpoint]
            if kind.eq_ignore_ascii_case("videos")
                && normalize_id(id) == normalize_id(self.item_id)
                && (*endpoint == "master.m3u8" || *endpoint == "stream"
                    || endpoint.starts_with("stream.") && !endpoint.contains('%')))
        {
            bail!("The server playback URL does not match the requested item");
        }
        let url = url::Url::parse(&format!("{server}{path}"))
            .map_err(|_| anyhow!("Invalid server playback URL"))?;
        let query = query(&url)?;
        let get = |key: &str| query.get(key).map(String::as_str);
        if get("mediasourceid") != Some(self.item_id)
            || get("playsessionid") != Some(self.session)
            || get("deviceid").is_some_and(|value| value != self.device_id)
            || get("static").is_some_and(|value| !value.eq_ignore_ascii_case("false"))
            || get("params").is_some()
            || url.fragment().is_some()
        {
            bail!("The server playback URL does not match the approved source and session");
        }
        Ok(url)
    }
}

/// `url`'s query by lowercased key; a repeated key is ambiguous.
fn query(url: &url::Url) -> Result<HashMap<String, String>> {
    let mut query = HashMap::new();
    for (key, value) in url.query_pairs() {
        if query
            .insert(key.to_ascii_lowercase(), value.into_owned())
            .is_some()
        {
            bail!("Ambiguous server playback URL");
        }
    }
    Ok(query)
}

/// What the server route at `path` does, from its query. Jellyfin's encoder can
/// override a named codec with stream copy unless copy is disabled, so only an explicit
/// `copy` or a disabled copy is evidence. Original accepts only routes that copy video.
fn conversion(query: &HashMap<String, String>, path: &str, original: bool) -> Result<Conversion> {
    let get = |key: &str| query.get(key).map(String::as_str);
    let copies = |codec, allow_copy| match (get(codec), get(allow_copy)) {
        (Some("copy"), None | Some("true")) => Some(true),
        (Some(codec), Some("false")) if !codec.is_empty() && !codec.contains("copy") => Some(false),
        _ => None,
    };
    let video = copies("videocodec", "allowvideostreamcopy");
    if original
        && (video != Some(true)
        // Jellyfin can add HLS variants that disable copy, even when the master asks for it.
        || path.ends_with("/master.m3u8")
        || get("subtitlestreamindex").is_some_and(|index| index != "-1")
        || get("alwaysburninsubtitlewhentranscoding").is_some_and(|flag| flag != "false"))
    {
        bail!(
            "The server did not offer a route that preserves the original video. Choose a quality limit to allow conversion."
        );
    }
    Ok(
        match (video, copies("audiocodec", "allowaudiostreamcopy")) {
            (Some(false), _) => Conversion::Video,
            (Some(true), Some(false)) => Conversion::Audio,
            (Some(true), Some(true)) => Conversion::Remux,
            _ => Conversion::Unknown,
        },
    )
}

#[cfg(test)]
mod tests {
    use super::Api;
    use crate::config::Cap;
    use crate::jellyfin::Picks;
    use crate::jellyfin::tests::{Server, api_for, scripted_server};
    use crate::jellyfin::{Conversion, PlaybackItem, Report, Route};

    /// A server answering each request with the next of `responses` (status, JSON
    /// body), and the requests it got (first line, then body).
    fn scripted_api(
        responses: Vec<(u16, serde_json::Value)>,
    ) -> (Api, std::sync::mpsc::Receiver<(String, String)>, Server) {
        let (requests_tx, requests_rx) = std::sync::mpsc::channel();
        let mut responses = responses.into_iter();
        let server = scripted_server(move |request| {
            requests_tx
                .send((request.line().to_string(), request.body.clone()))
                .unwrap();
            // one request too many fails
            let (status, body) = responses.next().unwrap_or((500, serde_json::Value::Null));
            let body = if body.is_null() {
                String::new()
            } else {
                body.to_string()
            };
            (status, body)
        });
        (api_for(&server).0, requests_rx, server)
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
            .map(|id| {
                serde_json::json!({"Id": id, "MediaStreams": [
                    {"Type": "Subtitle", "Index": 2, "IsTextSubtitleStream": true},
                    {"Type": "Subtitle", "Index": 3, "IsExternal": true}
                ]})
            })
            .collect();
        serde_json::json!({
            "Id": "i",
            "MediaSources": sources,
            "Chapters": [{"Name": "Start", "StartPositionTicks": 0}],
        })
    }

    const PICKS: Picks = Picks {
        audio: Some(1),
        subtitle: Some(2),
    };

    #[test]
    fn original_requires_approval_for_the_items_own_file_without_a_client_cap() {
        let (api, requests, _server) = scripted_api(vec![
            (200, item_json(&["other", "i"])),
            (
                200,
                serde_json::json!({"MediaSources": [{"Id": "i", "SupportsDirectPlay": true}], "PlaySessionId": "ps"}),
            ),
            (204, serde_json::Value::Null),
        ]);
        let item = futures::executor::block_on(
            api.playback_item("i", Cap::Original, |_| Picks::default()),
        )
        .unwrap();
        assert!(next_request(&requests).0.starts_with("GET /Items/i?"));
        let (line, body) = next_request(&requests);
        assert_eq!(line, "POST /Items/i/PlaybackInfo HTTP/1.1");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["MediaSourceId"], "i");
        assert!(body["MaxStreamingBitrate"].is_null());
        assert!(body["DeviceProfile"]["MaxStreamingBitrate"].is_null());
        assert!(body["DeviceProfile"]["CodecProfiles"].is_null());
        assert!(
            item.stream
                .url
                .ends_with("/Videos/i/stream?static=true&mediaSourceId=i")
        );
        assert_eq!(item.stream.route, Route::DirectPlay);
        assert!(!item.stream.route.has_encoder());
        futures::executor::block_on(api.report(Report::Start, &item, 0., false)).unwrap();
        let (line, body) = next_request(&requests);
        assert_eq!(line, "POST /Sessions/Playing HTTP/1.1");
        let body: serde_json::Value = serde_json::from_str(&body).unwrap();
        assert_eq!(body["PlaySessionId"], "ps");
        assert_eq!(body["MediaSourceId"], "i");
        assert_eq!(body["PlayMethod"], "DirectPlay");
        assert_eq!(item.chapters.len(), 1);
        assert!(
            api.external_subtitles(&item)[0]
                .url
                .contains("/Videos/i/i/Subtitles/3/")
        );
        assert!(
            api.subtitle_lines_url(&item, None, Some(2), None)
                .unwrap()
                .contains("/Videos/i/i/Subtitles/2/")
        );
    }

    #[test]
    fn direct_play_without_a_server_session_reports_its_own() {
        // none, and one too blank to name anything
        for session in [None, Some(" ")] {
            let mut answer =
                serde_json::json!({"MediaSources": [{"Id": "i", "SupportsDirectPlay": true}]});
            if let Some(session) = session {
                answer["PlaySessionId"] = session.into();
            }
            let (api, _requests, _server) =
                scripted_api(vec![(200, item_json(&["i"])), (200, answer)]);
            let item = futures::executor::block_on(
                api.playback_item("i", Cap::Original, |_| Picks::default()),
            )
            .unwrap();
            assert_eq!(item.stream.session_id.len(), 32, "{session:?}");
        }
    }

    #[test]
    fn missing_requested_source_cannot_play_another_edition() {
        let (api, requests, _server) =
            scripted_api(vec![(200, item_json(&["other"])), (200, item_json(&[]))]);
        for _ in 0..2 {
            let err = futures::executor::block_on(
                api.playback_item("i", Cap::Original, |_| Picks::default()),
            )
            .err()
            .expect("missing edition must be rejected");
            assert_eq!(
                err.to_string(),
                "The requested version of this item is unavailable"
            );
            assert!(next_request(&requests).0.starts_with("GET /Items/i?"));
        }
    }

    #[test]
    fn original_fails_closed_without_a_valid_offer_for_the_requested_file() {
        use serde_json::{Value, json};
        let cases = [
            (
                200,
                json!({"MediaSources": [{"Id": "other", "SupportsDirectPlay": true}]}),
            ),
            (
                200,
                json!({"ErrorCode": "NotAllowed", "MediaSources": [{"Id": "i", "SupportsDirectPlay": true}]}),
            ),
            (403, Value::Null),
            (404, Value::Null),
            (500, Value::Null),
            (
                200,
                json!({"MediaSources": [{"Id": "i", "SupportsDirectStream": true}]}),
            ),
            (
                200,
                json!({"MediaSources": [{"Id": "i", "TranscodingUrl": "/stream"}]}),
            ),
            (
                200,
                json!({"MediaSources": [{"Id": "i", "TranscodingUrl": "//elsewhere.invalid/stream"}], "PlaySessionId": "ps"}),
            ),
            (
                200,
                server_offer("/Videos/other/master.m3u8?MediaSourceId=i&PlaySessionId=ps"),
            ),
            (
                200,
                server_offer("/Videos/i/master.m3u8?MediaSourceId=other&PlaySessionId=ps"),
            ),
            (
                200,
                server_offer("/Videos/i/master.m3u8?MediaSourceId=i&PlaySessionId=other"),
            ),
            (
                200,
                server_offer("/Videos/i/master.m3u8?MediaSourceId=i&PlaySessionId=ps&Static=true"),
            ),
        ];
        for response in cases {
            let (api, requests, _server) = scripted_api(vec![(200, item_json(&["i"])), response]);
            assert!(
                futures::executor::block_on(
                    api.playback_item("i", Cap::Original, |_| Picks::default())
                )
                .is_err()
            );
            next_request(&requests);
            assert_eq!(
                next_request(&requests).0,
                "POST /Items/i/PlaybackInfo HTTP/1.1"
            );
        }
    }

    fn server_offer(path: &str) -> serde_json::Value {
        serde_json::json!({
            "MediaSources": [{"Id": "i", "SupportsDirectStream": true, "TranscodingUrl": path}],
            "PlaySessionId": "ps"
        })
    }

    #[test]
    fn direct_stream_only_uses_the_server_url_not_the_static_file() {
        use Conversion::*;
        for (codecs, conversion) in [
            ("VideoCodec=copy&AudioCodec=copy", Remux),
            (
                "VideoCodec=copy&AudioCodec=aac&AllowAudioStreamCopy=false",
                Audio,
            ),
            (
                "VideoCodec=h264&AudioCodec=aac&AllowVideoStreamCopy=false",
                Video,
            ),
            ("VideoCodec=h264&AudioCodec=aac", Unknown),
        ] {
            let path = format!("/Videos/i/master.m3u8?MediaSourceId=i&PlaySessionId=ps&{codecs}");
            let (api, requests, _server) =
                scripted_api(vec![(200, item_json(&["i"])), (200, server_offer(&path))]);
            let item = futures::executor::block_on(api.playback_item("i", Cap::Mbps(8), |_| PICKS))
                .unwrap();
            assert!(item.stream.url.ends_with(&path));
            assert_eq!(item.stream.route, Route::Server(conversion));
            assert_eq!(item.stream.session_id, "ps");
            assert!(api.subtitle_lines_url(&item, None, Some(2), None).is_none());
            next_request(&requests);
            let body: serde_json::Value = serde_json::from_str(&next_request(&requests).1).unwrap();
            assert_eq!(body["MaxStreamingBitrate"], 8_000_000);
            assert_eq!(body["AudioStreamIndex"], 1);
            assert_eq!(body["SubtitleStreamIndex"], 2);
            assert_eq!(body["AlwaysBurnInSubtitleWhenTranscoding"], true);
            assert_eq!(item.stream.drawn, Some(Some(2)));
        }
    }

    #[test]
    fn auto_plays_the_original_when_it_fits_else_the_highest_step_that_does() {
        let mbps = 1_000_000;
        for (file, link, cap) in [
            (2 * mbps, 9 * mbps, None),
            (7 * mbps, 9 * mbps, Some(4)),
            (30 * mbps, 30 * mbps, Some(20)),
            (60 * mbps, 100 * mbps, None),
            (60 * mbps, 55 * mbps, Some(40)),
            // nothing fits: the lowest step, not nothing
            (5 * mbps, mbps, Some(2)),
        ] {
            assert_eq!(super::fitting(file, link), cap, "{file} over {link}");
        }
        assert_eq!(super::step_below(30 * mbps), Some(20));
        assert_eq!(super::step_below(4 * mbps), Some(2));
        assert_eq!(super::step_below(2 * mbps), None);
    }

    #[test]
    fn auto_negotiates_under_the_limit_the_connection_takes() {
        let path = "/Videos/i/master.m3u8?MediaSourceId=i&PlaySessionId=ps&VideoCodec=h264";
        let mut item = item_json(&["i"]);
        item["MediaSources"][0]["Bitrate"] = 30_000_000.into();
        let (api, requests, _server) = scripted_api(vec![(200, item), (200, server_offer(path))]);
        // as after a stall: no new measurement
        api.assume_link(10);
        let item =
            futures::executor::block_on(api.playback_item("i", Cap::Auto, |_| PICKS)).unwrap();
        next_request(&requests);
        let body: serde_json::Value = serde_json::from_str(&next_request(&requests).1).unwrap();
        assert_eq!(body["MaxStreamingBitrate"], 10_000_000);
        assert_eq!(item.stream.cap, Some(10));
    }

    #[test]
    fn an_empty_speed_test_is_not_remembered_and_auto_plays_the_original() {
        let mut item = item_json(&["i"]);
        item["MediaSources"][0]["Bitrate"] = 30_000_000.into();
        let (api, requests, _server) = scripted_api(vec![
            (200, item),
            (200, serde_json::Value::Null),
            (
                200,
                serde_json::json!({"MediaSources": [{"Id": "i", "SupportsDirectPlay": true}]}),
            ),
        ]);
        let item =
            futures::executor::block_on(api.playback_item("i", Cap::Auto, |_| PICKS)).unwrap();
        assert_eq!(item.stream.cap, None);
        assert!(api.link.lock().unwrap().is_none());
        next_request(&requests);
        assert!(
            next_request(&requests)
                .0
                .starts_with("GET /Playback/BitrateTest?")
        );
        let body: serde_json::Value = serde_json::from_str(&next_request(&requests).1).unwrap();
        assert!(body["MaxStreamingBitrate"].is_null());
    }

    #[test]
    fn original_accepts_only_server_routes_that_keep_video_and_do_not_burn_subtitles() {
        use Conversion::*;
        let cases = [
            ("stream.mkv", "VideoCodec=copy&AudioCodec=copy", Some(Remux)),
            (
                "stream.mkv",
                "VideoCodec=copy&AudioCodec=aac&AllowAudioStreamCopy=false",
                Some(Audio),
            ),
            (
                "stream.mkv",
                "VideoCodec=h264&AllowVideoStreamCopy=false",
                None,
            ),
            ("stream.mkv", "VideoCodec=hevc", None),
            ("stream.mkv", "AudioCodec=copy", None),
            (
                "stream.mkv",
                "VideoCodec=copy&AllowVideoStreamCopy=false",
                None,
            ),
            ("stream.mkv", "VideoCodec=copy&SubtitleStreamIndex=2", None),
            (
                "stream.mkv",
                "VideoCodec=copy&AlwaysBurnInSubtitleWhenTranscoding=true",
                None,
            ),
            ("master.m3u8", "VideoCodec=copy&AudioCodec=copy", None),
        ];
        for (endpoint, hints, expected) in cases {
            let path = format!("/Videos/i/{endpoint}?MediaSourceId=i&PlaySessionId=ps&{hints}");
            let (api, _requests, _server) =
                scripted_api(vec![(200, item_json(&["i"])), (200, server_offer(&path))]);
            let result = futures::executor::block_on(
                api.playback_item("i", Cap::Original, |_| Picks::default()),
            );
            if let Some(expected) = expected {
                let item = result.unwrap();
                assert_eq!(item.stream.route, Route::Server(expected));
                assert!(item.stream.url.ends_with(&path));
            } else {
                let err = result
                    .err()
                    .expect("Original must reject an unproven route");
                assert!(err.to_string().contains("preserves the original video"));
            }
        }
    }

    #[test]
    fn cancelling_a_server_stream_before_start_only_deletes_its_encoder() {
        let path = "/Videos/i/master.m3u8?MediaSourceId=i&PlaySessionId=ps";
        let (api, requests, _server) = scripted_api(vec![
            (200, item_json(&["i"])),
            (200, server_offer(path)),
            (204, serde_json::Value::Null),
        ]);
        let item =
            futures::executor::block_on(api.playback_item("i", Cap::Mbps(8), |_| PICKS)).unwrap();
        futures::executor::block_on(api.stop_encoder(&item)).unwrap();
        next_request(&requests);
        next_request(&requests);
        assert_eq!(
            next_request(&requests).0,
            "DELETE /Videos/ActiveEncodings?deviceId=device&playSessionId=ps HTTP/1.1"
        );
    }

    #[test]
    fn stopped_and_the_encoder_delete_go_together_and_either_may_fail() {
        use std::io::{Read as _, Write as _};
        use std::net::TcpListener;
        use std::sync::mpsc::channel;
        use std::time::Duration;

        const STOPPED: &str = "POST /Sessions/Playing/Stopped HTTP/1.1";
        const DELETE: &str = "DELETE /Videos/ActiveEncodings?deviceId=device&playSessionId=transcode-session HTTP/1.1";
        let wait = Duration::from_secs(5);

        for (reported, stopped) in [(500, 204), (204, 500), (204, 204)] {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let server = format!("http://{}", listener.local_addr().unwrap());
            let (requests_tx, requests) = channel();
            // answers neither request until the test has seen both arrive
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let mut stream = stream.unwrap();
                    let requests_tx = requests_tx.clone();
                    std::thread::spawn(move || {
                        let mut buf = [0; 4096];
                        let n = stream.read(&mut buf).unwrap();
                        let request = String::from_utf8_lossy(&buf[..n]);
                        let line = request.lines().next().unwrap().to_string();
                        let status = if line == DELETE { stopped } else { reported };
                        let (release, held) = channel::<()>();
                        requests_tx.send((line, release)).unwrap();
                        let _ = held.recv_timeout(Duration::from_secs(10));
                        write!(
                            stream,
                            "HTTP/1.1 {status} Test\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        )
                        .unwrap();
                    });
                }
            });
            let (api, _expired) = api_for(&server);
            let mut item: PlaybackItem =
                serde_json::from_value(serde_json::json!({"Id": "item"})).unwrap();
            item.stream.session_id = "transcode-session".into();
            item.stream.route = Route::Server(Conversion::Remux);
            let report = std::thread::spawn(move || {
                futures::executor::block_on(api.report(Report::Stopped, &item, 12., false))
            });

            let mut held: Vec<_> = (0..2)
                .map(|_| requests.recv_timeout(wait).expect("sent without waiting"))
                .collect();
            held.sort_by(|a, b| b.0.cmp(&a.0));
            assert_eq!([held[0].0.as_str(), held[1].0.as_str()], [STOPPED, DELETE]);
            drop(held);
            let result = report.join().unwrap();
            assert_eq!(result.is_ok(), reported == 204 && stopped == 204);
            if reported == 500 {
                assert_eq!(
                    result
                        .unwrap_err()
                        .downcast_ref::<crate::jellyfin::HttpStatus>()
                        .unwrap()
                        .0,
                    500
                );
            }
        }
    }

    #[test]
    fn a_speed_test_that_stalls_ends_within_its_budget() {
        use std::io::{BufRead, BufReader, Write as _};

        const HEAD: &[u8] = b"HTTP/1.1 200 OK\r\nContent-Length: 1000000\r\n\r\n";
        // stalls before the headers, before the first byte, and after some of them
        for (sent, measured) in [
            (Vec::new(), false),
            (HEAD.to_vec(), false),
            ([HEAD, &[0; 4096]].concat(), true),
        ] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let server = format!("http://{}", listener.local_addr().unwrap());
            let (release, wait) = std::sync::mpsc::channel::<()>();
            let serving = std::thread::spawn(move || {
                let (stream, _) = listener.accept().unwrap();
                let mut request = BufReader::new(stream);
                let mut line = String::new();
                while line != "\r\n" {
                    line.clear();
                    assert_ne!(request.read_line(&mut line).unwrap(), 0);
                }
                request.get_mut().write_all(&sent).unwrap();
                let _ = wait.recv_timeout(std::time::Duration::from_secs(20));
            });
            let api = api_for(&server).0;
            let start = std::time::Instant::now();
            let result = futures::executor::block_on(api.measure_link());
            let elapsed = start.elapsed();
            release.send(()).unwrap();
            serving.join().unwrap();
            assert_eq!(result.is_ok(), measured, "{result:?}");
            assert!(elapsed < std::time::Duration::from_secs(5), "{elapsed:?}");
        }
    }
}
