//! Scrub-preview sprite sheets of the loaded item. Fetched with the session's header,
//! so no URL carries a token, and owned by `Playback`, so they leave with its item.

use std::sync::Arc;

use gpui_kit::*;

use crate::jellyfin::Api;

/// Sheets kept, loading ones included; a decoded one can take over 20 MB.
const KEPT: usize = 3;

struct Sheet {
    /// Names the item, media source, resolution and tile.
    url: String,
    /// `None` while loading, and for good when the fetch failed.
    image: Option<Arc<RenderImage>>,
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
            let sheet = self.0.remove(at);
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
                _fetch,
            });
        }
        self.0.last().and_then(|sheet| sheet.image.clone())
    }

    fn fetch(url: String, api: Api, cx: &mut Context<Self>) -> Task<()> {
        let renderer = cx.svg_renderer();
        cx.spawn(async move |this, cx| {
            let image = match api.image_bytes(&url).await {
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
                Err(err) => crate::log::write(&format!("scrub preview fetch failed: {err}")),
            })
            .ok();
        })
    }
}
