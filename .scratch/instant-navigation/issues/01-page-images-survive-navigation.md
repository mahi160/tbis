# 01 — Page images survive navigation

**What to build:** Home, Search and the Movies/Series grids keep their decoded images in an `LruImages` cache that is stored in GPUI element state. GPUI drops element state for anything not drawn in a frame, so opening Settings (or a detail page, or the Player) frees every Home image, and going back downloads and decodes all of them again. Make each view own its cache entity, so the cache lives as long as the view (the whole signed-in session) and stays bounded by the same LRU limits.

**Model:** haiku

**Blocked by:** None.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. Live navigation and memory after visiting all four pages were not measured. The four caches retain the original eviction thresholds of 120 + 200 + 200 + 120 entries.

**Read first:** `src/components/image_cache.rs` (all of it), `src/home.rs` (`struct HomeView`, `fn new`, the end of `fn render` where `image_cache(lru_images("home-images", IMAGES_KEPT))` is), `src/library.rs` (`struct LibraryView`, `fn new`, `fn render`, `POSTERS_KEPT`), `src/search.rs` (`struct SearchView`, `fn new`, `fn render`), `src/app.rs` (`fn main_screen`, where the three views are created with `cx.new`), and `~/.cargo/registry/src/*/gpui-pre-0.3.15/src/elements/image_cache.rs` (`trait ImageCacheProvider`, `impl<T: ImageCache> ImageCacheProvider for Entity<T>`).

## Background

`LruProvider::provide` does two things each frame: it fetches (or creates) the cache entity from element state, and it sets `cache.pass_start = cache.clock`. The second part matters: `LruImages::load` only evicts entries drawn before the current pass, so a pass that draws more than `max` images does not evict and refetch its own images every frame (see the comment in `load`). Keep that behaviour; only the storage changes.

## Steps

1. In `src/components/image_cache.rs`:
   1. Make the constructor public: `pub fn new(max: usize, cx: &mut Context<Self>) -> Self`.
   2. Replace `lru_images` and `LruProvider` with a provider that wraps an entity the view owns:

      ```rust
      /// `image_cache(...)` provider for a cache the view owns, so its images outlive
      /// frames where the page isn't drawn (another page on top, Player open).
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
      ```

      `Entity<LruImages>` converts into `AnyImageCache` with `.into()` (that is exactly what GPUI's own `impl ImageCacheProvider for Entity<T>` does). If the compiler disagrees, stop and record the error under Status.
   3. Update the module doc comment and the struct doc so they no longer mention element state.
   4. Leave `LruImages::load`, `on_release` and the eviction logic unchanged.
2. In `src/home.rs`:
   1. Add a field to `HomeView`: `/// Lives with the view so its images survive pages drawn on top.` `images: Entity<LruImages>,`
   2. `HomeView::new` now needs `cx`: change the signature to `pub fn new(api: Api, layout: HomeLayout, cx: &mut Context<Self>) -> Self` and set `images: cx.new(|cx| LruImages::new(IMAGES_KEPT, cx)),`.
   3. In `fn render`, replace `image_cache(lru_images("home-images", IMAGES_KEPT))` with `image_cache(lru_images(&self.images))`.
   4. Replace the comment above it (`// rows' images freed when page stops rendering`) with `// the view owns the cache, so returning to Home shows images at once`.
   5. Fix imports: `use crate::components::image_cache::{LruImages, lru_images};`.
3. In `src/library.rs`, do the same with `POSTERS_KEPT`: field `images: Entity<LruImages>`, `pub fn new(kind: Kind, api: Api, sort: Sort, grouping: LibraryGrouping, cx: &mut Context<Self>) -> Self`, and in `fn render` replace the whole `image_cache(lru_images(SharedString::from(format!("posters-{}", self.title())), POSTERS_KEPT))` call with `image_cache(lru_images(&self.images))`. Replace the comment `// posters freed when page stops rendering` with `// the view owns the cache, so returning to this tab shows posters at once`.
4. In `src/search.rs`, do the same with `IMAGES_KEPT`: field `images`, `pub fn new(api: Api, local: [Entity<LibraryView>; 2], recent: Vec<String>, cx: &mut Context<Self>) -> Self`, and replace `image_cache(lru_images("search-images", IMAGES_KEPT))`. Replace `// result images freed when page stops rendering` with `// the view owns the cache, so reopening Search shows images at once`.
5. In `src/app.rs`, `fn main_screen`, pass `cx` to the three constructors. The closures that ignore it (`cx.new(|_| LibraryView::new(...))`, `cx.new(|_| SearchView::new(...))`) become `cx.new(|cx| ...(..., cx))`; Home's closure already has `cx`.
6. Search the repo for any other `lru_images(` or `LruProvider` use (`rg -n "lru_images|LruProvider" src`) and update it the same way.

## Done when

- [x] `rg -n "with_element_state" src/components/image_cache.rs` finds nothing
- [x] Home, Movies, Series and Search each own one `Entity<LruImages>` created in `new`
- [ ] Home → Settings → Back: Home's posters and hero appear at once, with no blank placeholders
- [ ] Home → Movies → Home: same
- [ ] Scrolling a large Movies grid to the end and back still keeps memory bounded (Activity Monitor: memory stops growing after the first full scroll)

**Check:** the gate in `PLAN.md`, then the runtime steps above with `cargo run --release`. Memory note for the Status: the four caches now coexist, at most 120 + 200 + 200 + 120 decoded images (about 0.6 MB each). Write the observed memory after visiting all four pages under Status.
