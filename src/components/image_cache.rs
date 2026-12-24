//! View-owned image cache for poster grids and rows: keeps recently drawn images
//! when a page is hidden and evicts older images once the cache reaches its limit.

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
            .paint(id, inspector_id, bounds, layout, prepaint, window, cx)
    }
}

struct Provider(Entity<LruImages>);

impl ImageCacheProvider for Provider {
    fn provide(&mut self, _window: &mut Window, cx: &mut App) -> AnyImageCache {
        self.0.update(cx, |cache, _| cache.pass_start = cache.clock);
        self.0.clone().into()
    }
}

/// A view's least-recently-used cache of decoded images.
pub struct LruImages {
    max: usize,
    /// Bumped on every load; an entry's stamp is when it was last drawn.
    clock: u64,
    /// `clock` when the current layout, prepaint or paint pass began.
    pass_start: u64,
    images: HashMap<u64, (ImageCacheItem, u64)>,
}

impl LruImages {
    pub fn new(max: usize, cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (item, _) in std::mem::take(&mut this.images).into_values() {
                if let Some(Ok(image)) = item.get() {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();
        Self {
            max,
            clock: 0,
            pass_start: 0,
            images: HashMap::new(),
        }
    }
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
        if self.images.len() >= self.max
            && let Some(oldest) = self
                .images
                .iter()
                .min_by_key(|(_, (_, used))| *used)
                // one pass drawing more than `max` images would otherwise evict and
                // refetch all of them every frame, exhausting the OS's local ports
                .filter(|(_, (_, used))| *used <= self.pass_start)
                .map(|(key, _)| *key)
            && let Some((item, _)) = self.images.remove(&oldest)
            && let Some(Ok(image)) = item.get()
        {
            cx.drop_image(image, Some(window));
        }
        let item = ImageCacheItem::new(resource, cx);
        let result = item.use_image(window);
        self.images.insert(key, (item, self.clock));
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
                    .map(|_| img("https://example.com/poster").size_4())
                    .collect::<Vec<_>>()
            });
            cached_images(&self.images, list.size_full()).size_full()
        }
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
            images: cx.new(|cx| LruImages::new(8, cx)),
        });
        cx.run_until_parked();

        // a second fetch is gpui's own cache, which never lets an image go
        assert_eq!(fetches.load(Ordering::SeqCst), 1);
    }
}
