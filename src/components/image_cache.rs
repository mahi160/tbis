//! View-owned image cache for poster grids and rows: keeps recently drawn images
//! when a page is hidden and evicts older images once the cache reaches its limit.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::*;

/// `image_cache(...)` provider for a cache that outlives frames where the view is hidden.
pub fn lru_images(cache: &Entity<LruImages>) -> LruProvider {
    LruProvider(cache.clone())
}

pub struct LruProvider(Entity<LruImages>);

impl ImageCacheProvider for LruProvider {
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
    /// `clock` when the current layout or paint pass began.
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
