# 04 — Reopening a detail page reuses it

**What to build:** Every time a Movie, Episode or Series page opens, `open_movie` / `open_series` build a new `MovieView` / `SeriesView`, which starts empty and fetches everything. Keep the most recently opened detail views and reuse one when the same item opens again: it shows its content (and, for a Series, the season and scroll position) at once. Until ticket 07, a reused view still refreshes in the background when it reopens, so its data is as fresh as today.

**Model:** haiku

**Blocked by:** None.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. Reopening, preserved season/scroll, stack navigation, eviction, and toggles were not exercised against a real server.

**Read first:** `src/app.rs` (`struct Main`, `struct Detail`, `fn set_detail`, `fn open_movie`, `fn open_series`, the `Nav::Back` arm of `fn on_nav`, `fn main_screen` where `Main { ... }` is built), `src/movie.rs` (`struct MovieView`, `fn refresh`), `src/series.rs` (`struct SeriesView`, `fn refresh`), `~/.cargo/registry/src/*/gpui-pre-0.3.15/src/view.rs` (`AnyView::entity_id`).

## Steps

1. Add an id accessor to each view:
   - `src/movie.rs`, in `impl MovieView`: `pub fn id(&self) -> &str { &self.movie.id }` with doc `/// The Movie or Episode shown.`
   - `src/series.rs`, in `impl SeriesView`: `pub fn id(&self) -> &str { &self.series.id }` with doc `/// The Series shown.`
2. In `src/app.rs`:
   1. Add a constant near the top: `/// Detail pages kept for instant reopening, per kind.` `const DETAILS_KEPT: usize = 8;`
   2. Add to `struct Main`:

      ```rust
      /// Recently opened detail pages, oldest first; reopening one reuses it.
      recent_movies: Vec<Entity<MovieView>>,
      recent_series: Vec<Entity<SeriesView>>,
      ```

      and initialise both to `Vec::new()` in `fn main_screen`.
   3. Add a free function (generic, used for both kinds):

      ```rust
      /// The kept view for `id`, moved to the newest slot; None when there isn't one or
      /// it is already on the detail stack (a second subscription would double its Nav events).
      fn reuse<V: 'static>(
          recent: &mut Vec<Entity<V>>,
          details: &[Detail],
          id: &str,
          view_id: impl Fn(&V) -> &str,
          cx: &App,
      ) -> Option<Entity<V>> {
          let ix = recent.iter().position(|view| view_id(view.read(cx)) == id)?;
          let view = recent.remove(ix);
          if details.iter().any(|detail| detail.view.entity_id() == view.entity_id()) {
              recent.insert(ix, view);
              return None;
          }
          recent.push(view.clone());
          Some(view)
      }

      /// Keeps `view` as the newest, dropping the oldest beyond `DETAILS_KEPT`.
      fn remember<V: 'static>(recent: &mut Vec<Entity<V>>, view: &Entity<V>) {
          recent.push(view.clone());
          if recent.len() > DETAILS_KEPT {
              recent.remove(0);
          }
      }
      ```

      If `view.read(cx)` needs a different context type than `&App` here, check how `app.rs` already calls `.read(cx)` and match it.
   4. Change `fn open_movie`:

      ```rust
      let Screen::Main(main) = &mut self.screen else {
          return;
      };
      let detail = match reuse(&mut main.recent_movies, &main.details, &movie.id, MovieView::id, cx) {
          Some(view) => {
              // shown at once; refreshed in the background until server push makes it unnecessary
              view.update(cx, |view, cx| view.refresh(cx));
              view
          }
          None => {
              let (api, movie) = (main.api.clone(), movie.clone());
              let view = cx.new(|cx| MovieView::new(api, movie, cx));
              remember(&mut main.recent_movies, &view);
              view
          }
      };
      ```

      then the existing `refresh_view` / `self.set_detail(...)` lines unchanged. (`main` was `&self.screen`; it is now `&mut self.screen`. End the borrow before `self.set_detail` the way the current code does: the `let refresh_view = detail.clone();` line already only uses `detail`.)
   5. Change `fn open_series` the same way with `recent_series`, `SeriesView::id` and `SeriesView::new`.
3. Do not change `open_settings` or `open_stats`; those pages are cheap and not kept.

## Done when

- [ ] Open a Movie, Back, open the same Movie: the page appears with its overview and cast at once (no empty state)
- [ ] Open a Series, pick season 2 and scroll down, Back, open it again: season 2 and the scroll position are kept
- [ ] Series → Episode → (the Episode page's link back to its Series, if there is one) works and Back walks the stack correctly; clicking Play once starts one Player, not two
- [ ] Opening nine different Movies, then the first again, builds a new view (the oldest was dropped)
- [ ] Watched/favorite toggles on a reused page still work and still show errors

**Check:** the gate in `PLAN.md`, then the runtime list above.
