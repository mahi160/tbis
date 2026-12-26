//! The app's one cache of decoded images: keeps recently drawn ones while their page
//! is hidden, and lets the longest-unused go once they outgrow a byte budget.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

/// Draws `child` with its images held by `cache`, which outlives frames where the view
/// is hidden.
pub fn cached_images(cache: &Entity<LruImages>, child: impl IntoElement) -> CachedImages {
    CachedImages {
        cache: cache.clone(),
        inner: image_cache(Provider(cache.clone())).child(child),
    }
}

/// gpui's `image_cache` attaches the cache for layout and paint only. `uniform_list` and
/// `WindowedRows` build their rows in prepaint, where those images would go to gpui's
/// own cache instead: fetched twice, and never freed.
pub struct CachedImages {
    cache: Entity<LruImages>,
    inner: ImageCacheElement,
}

impl Styled for CachedImages {
    fn style(&mut self) -> &mut StyleRefinement {
        self.inner.style()
    }
}

impl Element for CachedImages {
    type RequestLayoutState = <ImageCacheElement as Element>::RequestLayoutState;
    type PrepaintState = <ImageCacheElement as Element>::PrepaintState;

    fn id(&self) -> Option<ElementId> {
        self.inner.id()
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        self.inner.source_location()
    }

    fn request_layout(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        self.inner.request_layout(id, inspector_id, window, cx)
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        let cache = Provider(self.cache.clone()).provide(window, cx);
        window.with_image_cache(Some(cache), |window| {
            self.inner
                .prepaint(id, inspector_id, bounds, layout, window, cx)
        })
    }

    fn paint(
        &mut self,
        id: Option<&GlobalElementId>,
        inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.inner
            .paint(id, inspector_id, bounds, layout, prepaint, window, cx);
        // loads finish after the miss that started them, and may be the last miss
        self.cache.update(cx, |cache, cx| {
            if cache.unsettled {
                cache.evict(window, cx);
            }
        });
    }
}

struct Provider(Entity<LruImages>);

impl ImageCacheProvider for Provider {
    fn provide(&mut self, _window: &mut Window, cx: &mut App) -> AnyImageCache {
        self.0.update(cx, |cache, _| {
            cache.on_screen = cache.pass_start;
            cache.pass_start = cache.clock;
        });
        self.0.clone().into()
    }
}

/// A least-recently-used cache of decoded images.
pub struct LruImages {
    /// Decoded bytes to keep; each is held again as graphics memory.
    budget: usize,
    /// Bumped on every load; an entry's stamp is when it was last drawn.
    clock: u64,
    /// `clock` when the current layout, prepaint or paint pass began.
    pass_start: u64,
    /// `pass_start` of the pass before: what was drawn since is still on screen.
    on_screen: u64,
    /// Loads are still running or the images are over budget, so each pass looks again.
    unsettled: bool,
    images: HashMap<u64, (ImageCacheItem, u64)>,
}

impl LruImages {
    pub fn new(budget: usize, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| this.clear(None, cx)).detach();
        Self {
            budget,
            clock: 0,
            pass_start: 0,
            on_screen: 0,
            unsettled: false,
            images: HashMap::new(),
        }
    }

    /// Lets every image go.
    pub fn clear(&mut self, mut window: Option<&mut Window>, cx: &mut App) {
        for (item, _) in std::mem::take(&mut self.images).into_values() {
            if let Some(Ok(image)) = item.get() {
                cx.drop_image(image, window.as_deref_mut());
            }
        }
    }

    /// Drops failed loads, so they are tried again when next shown, then the
    /// longest-unused images until the rest fit the budget. What is on screen stays,
    /// whatever its size: evicting it would refetch it every frame.
    fn evict(&mut self, window: &mut Window, cx: &mut App) {
        let kept = self.on_screen;
        self.images
            .retain(|_, (item, used)| *used > kept || !matches!(item.get(), Some(Err(_))));
        let mut total = 0;
        let mut loading = false;
        let mut idle = Vec::new();
        for (key, (item, used)) in &self.images {
            match item.get() {
                None => loading = true,
                Some(Err(_)) => {}
                Some(Ok(image)) => {
                    let size = decoded_bytes(&image);
                    total += size;
                    if *used <= kept {
                        idle.push((*used, *key, size));
                    }
                }
            }
        }
        if total <= self.budget {
            self.unsettled = loading;
            return;
        }
        idle.sort_unstable();
        for (_, key, size) in idle {
            if total <= self.budget {
                break;
            }
            if let Some((item, _)) = self.images.remove(&key)
                && let Some(Ok(image)) = item.get()
            {
                cx.drop_image(image, Some(window));
                total -= size;
            }
        }
        self.unsettled = loading || total > self.budget;
    }
}

fn decoded_bytes(image: &RenderImage) -> usize {
    (0..image.frame_count())
        .map(|frame| {
            let size = image.size(frame);
            size.width.0 as usize * size.height.0 as usize * 4
        })
        .sum()
}

impl ImageCache for LruImages {
    fn load(
        &mut self,
        resource: &Resource,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Result<Arc<RenderImage>, ImageCacheError>> {
        self.clock += 1;
        let key = hash(resource);
        if let Some((item, used)) = self.images.get_mut(&key) {
            *used = self.clock;
            return item.use_image(window);
        }
        self.evict(window, cx);
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.images.insert(key, (item, self.clock));
        self.unsettled = true;
        result
    }
}

#[cfg(test)]
mod tests {
    // both globs below bring gpui's `test` attribute, which would shadow the built-in one
    use core::prelude::v1::test;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use gpui_kit::http_client::{FakeHttpClient, Response};

    use super::*;

    /// A list whose cards are built only once its size is known, like every poster grid.
    struct Grid {
        images: Entity<LruImages>,
    }

    impl Render for Grid {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let list = uniform_list("grid", 1, |range, _, _| {
                range
                    .map(|_| img("https://example.com/poster").size(rems(1.)))
                    .collect::<Vec<_>>()
            });
            cached_images(&self.images, list.size_full()).size_full()
        }
    }

    /// A 1x1 GIF: four bytes once decoded.
    const PIXEL: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\0\0\0\xff\xff\xff!\xf9\x04\0\0\0\0\0,\0\0\0\0\x01\0\x01\0\0\x02\x02D\x01\0;";

    /// Draws one image, chosen by the test.
    struct Single {
        images: Entity<LruImages>,
        url: SharedString,
    }

    impl Render for Single {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            cached_images(&self.images, img(self.url.clone()).size(rems(1.))).size_full()
        }
    }

    #[gpui_kit::test]
    fn the_longest_unused_images_go_once_the_budget_is_full(cx: &mut TestAppContext) {
        let fetched = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = fetched.clone();
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |request| {
                let path = request.uri().path().to_string();
                let failing = path == "/broken";
                log.lock().unwrap().push(path);
                async move {
                    Ok(Response::builder()
                        .status(if failing { 500 } else { 200 })
                        .body(PIXEL.to_vec().into())?)
                }
            }))
        });
        let (view, cx) = cx.add_window_view(|_, cx| Single {
            // room for two
            images: cx.new(|cx| LruImages::new(8, cx)),
            url: "https://jf/a".into(),
        });
        let mut show = |url: SharedString| {
            view.update(cx, |view, cx| {
                view.url = url;
                cx.notify();
            });
            cx.run_until_parked();
        };
        let pages = [
            "a", "b", "c", "d", "c", "a", "broken", "d", "c", "b", "broken",
        ];
        for page in pages {
            show(format!("https://jf/{page}").into());
        }

        // `c` stayed while recently drawn; `a` and `b` had made way and came back; once
        // `d` loaded over the budget `c`, drawn before `a`, went without waiting for
        // another miss; the failure, long off screen, is tried again
        assert_eq!(
            *fetched.lock().unwrap(),
            [
                "/a", "/b", "/c", "/d", "/a", "/broken", "/d", "/c", "/b", "/broken"
            ]
        );
    }

    /// Draws the first `count` of four images.
    struct Row {
        images: Entity<LruImages>,
        count: usize,
    }

    impl Render for Row {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let images = (["a", "b", "c", "d"].into_iter().take(self.count))
                .map(|name| img(format!("https://jf/{name}")).size(rems(1.)));
            cached_images(&self.images, div().children(images).size_full()).size_full()
        }
    }

    #[gpui_kit::test]
    fn loads_that_finish_together_are_trimmed_without_another_miss(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(|_| async {
                Ok(Response::builder().body(PIXEL.to_vec().into())?)
            }))
        });
        let (view, cx) = cx.add_window_view(|_, cx| Row {
            // room for two
            images: cx.new(|cx| LruImages::new(8, cx)),
            count: 4,
        });
        cx.run_until_parked();
        // all on screen, so all kept
        let held = |cx: &mut VisualTestContext| {
            view.read_with(cx, |view, cx| view.images.read(cx).images.len())
        };
        assert_eq!(held(cx), 4);

        // nothing left to fetch: a page showing only what is cached
        for _ in 0..3 {
            view.update(cx, |view, cx| {
                view.count = 1;
                cx.notify();
            });
            cx.run_until_parked();
        }
        assert_eq!(held(cx), 2);
    }

    #[gpui_kit::test]
    fn a_lazy_lists_posters_are_fetched_once_by_their_cache(cx: &mut TestAppContext) {
        let fetches = Arc::new(AtomicUsize::new(0));
        let count = fetches.clone();
        cx.update(|cx| {
            cx.set_http_client(FakeHttpClient::create(move |_| {
                count.fetch_add(1, Ordering::SeqCst);
                async { Ok(Response::builder().status(404).body(Default::default())?) }
            }))
        });
        cx.add_window_view(|_, cx| Grid {
            images: cx.new(|cx| LruImages::new(1 << 20, cx)),
        });
        cx.run_until_parked();

        // a second fetch is gpui's own cache, which never lets an image go
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
    }
}
