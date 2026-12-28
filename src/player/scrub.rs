//! Scrub-preview sprite sheets of the loaded item. Fetched with the session's header,
//! so no URL carries a token, and owned by `Playback`, so they leave with its item.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::jellyfin::Api;

/// Sheets kept, loading ones included; a decoded one can take over 20 MB.
const KEPT: usize = 3;

/// How long a failed sheet shows nothing before hovering it asks again.
const RETRY_AFTER: Duration = Duration::from_secs(5);

struct Sheet {
    /// Names the item, media source, resolution and tile.
    url: String,
    /// `None` while loading or failed.
    image: Option<Arc<RenderImage>>,
    failed_at: Option<Instant>,
    /// Dropped with the sheet, which cancels a fetch still running.
    _fetch: Task<()>,
}

/// Least recently asked for first.
pub(super) struct ScrubTiles(Vec<Sheet>);

impl ScrubTiles {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for image in this.0.drain(..).filter_map(|sheet| sheet.image) {
                cx.drop_image(image, None);
            }
        })
        .detach();
        Self(Vec::new())
    }

    /// The sheet at `url`, fetching it when it isn't kept.
    pub(super) fn get(
        &mut self,
        url: String,
        api: &Api,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(at) = self.0.iter().position(|sheet| sheet.url == url) {
            let mut sheet = self.0.remove(at);
            let now = cx.background_executor().now();
            if (sheet.failed_at).is_some_and(|at| now.duration_since(at) >= RETRY_AFTER) {
                sheet.failed_at = None;
                sheet._fetch = Self::fetch(url, api.clone(), cx);
            }
            self.0.push(sheet);
        } else {
            if self.0.len() >= KEPT
                && let Some(image) = self.0.remove(0).image
            {
                // deferred: the window being drawn can't be reached from here
                cx.defer(move |cx| cx.drop_image(image, None));
            }
            let _fetch = Self::fetch(url.clone(), api.clone(), cx);
            self.0.push(Sheet {
                url,
                image: None,
                failed_at: None,
                _fetch,
            });
        }
        self.0.last().and_then(|sheet| sheet.image.clone())
    }

    fn fetch(url: String, api: Api, cx: &mut Context<Self>) -> Task<()> {
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            let image = match api.bytes(&url).await {
                Ok(bytes) => {
                    cx.background_spawn(async move {
                        Image::from_bytes(ImageFormat::Jpeg, bytes).to_image_data(renderer)
                    })
                    .await
                }
                Err(err) => Err(err),
            };
            this.update(cx, |this, cx| match image {
                Ok(image) => {
                    if let Some(sheet) = this.0.iter_mut().find(|sheet| sheet.url == url) {
                        sheet.image = Some(image);
                        cx.notify();
                    }
                }
                Err(err) => {
                    crate::log::write(&format!("scrub preview fetch failed: {err}"));
                    let now = cx.background_executor().now();
                    if let Some(sheet) = this.0.iter_mut().find(|sheet| sheet.url == url) {
                        sheet.failed_at = Some(now);
                    }
                }
            })
            .ok();
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use futures::channel::mpsc;
    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::{RETRY_AFTER, ScrubTiles};
    use crate::jellyfin::{Api, Session};

    #[gpui_kit::test]
    fn a_failed_sheet_is_asked_for_again_without_a_storm(cx: &mut TestAppContext) {
        let asked = Arc::new(AtomicUsize::new(0));
        let seen = asked.clone();
        let http = FakeHttpClient::create(move |_| {
            seen.fetch_add(1, Ordering::SeqCst);
            async { Ok(Response::builder().status(500).body(AsyncBody::empty())?) }
        });
        let session = Session {
            server: "http://jellyfin.test".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        let (expired, _) = mpsc::unbounded();
        let server = session.server.clone();
        let api = Api::new(http, session, server, "device".into(), expired);
        let tiles = cx.new(ScrubTiles::new);
        let hover = |cx: &mut TestAppContext| {
            tiles.update(cx, |tiles, cx| {
                tiles.get("http://jellyfin.test/sheet".into(), &api, cx);
            });
            cx.run_until_parked();
            asked.load(Ordering::SeqCst)
        };
        assert_eq!(hover(cx), 1);
        assert_eq!(hover(cx), 1);
        cx.executor().advance_clock(RETRY_AFTER);
        assert_eq!(hover(cx), 2);
        assert_eq!(hover(cx), 2);
    }
}
