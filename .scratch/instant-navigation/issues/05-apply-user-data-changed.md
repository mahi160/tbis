# 05 — Apply `UserDataChanged`

**What to build:** When the server pushes `UserDataChanged` (something was marked watched or favorite, or playback stopped and saved a resume position, from this app or any other device), update every place that shows it:

- **Movies/Series grids and Search results:** patch the matching cards in place (check badge, progress bar). No request.
- **Home:** patch its cards in place, then reload Home's rows, because which items belong in Continue Watching and Next Up depends on watched state. Reload now if Home is on screen, otherwise mark it stale so the next visit reloads it.
- **Detail pages** (open or kept by ticket 04) that show a changed item: refresh that page.

Until ticket 07 the navigation reloads stay, so this ticket only makes changes appear sooner; nothing gets less fresh.

**Model:** haiku

**Blocked by:** 03, 04.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. The Series-grid unknown-ID test passes. Live badges, playback updates, and detail refreshes were not exercised against a real server.

**Read first:** `PLAN.md` → "Facts worth knowing" (`UserDataChanged` includes the item and its direct parent: an Episode's Season, not its Series), `src/jellyfin/socket.rs` (`UserDataChange`, `apply_user_data`), `src/app.rs` (`fn on_server_event` from ticket 03, `struct Main`, `fn searching`, `fn render`'s `search_shown` expression, `recent_movies` / `recent_series` from ticket 04), `src/home.rs` (`struct Rows`, `fn mark_stale`, `fn refresh`), `src/library.rs` (`struct LibraryView`, `fn mark_stale`, `fn refresh`), `src/search.rs` (`struct Results`), `src/movie.rs`, `src/series.rs` (`struct SeriesView`: `series`, `seasons`, `episodes`).

## Steps

1. **Is a tab on screen?** In `src/app.rs`, `impl Main`:

   ```rust
   /// Whether `tab`'s page is what the window shows (no detail page, Search or Player over it).
   fn tab_visible(&self, tab: Tab, cx: &App) -> bool {
       let search_shown =
           self.searching(cx) || (self.search_open && self.search.read(cx).has_recent());
       self.tab == tab && self.details.is_empty() && self.player.is_none() && !search_shown
   }
   ```

   The `search_shown` expression must match the one in `AppView::render`. Make `render` call a shared helper instead if you can do it without changing behaviour: add `fn search_shown(&self, cx: &App) -> bool` on `Main` and use it in both places.
   `Tab` needs `PartialEq` for `==`; add it to its derive if missing.
2. **Home**, `src/home.rs`, in `impl HomeView`:

   ```rust
   /// Server push: patches shown cards, then reloads the rows (membership depends on
   /// watched state) now when on screen, else on the next visit.
   pub fn apply_user_data(&mut self, changes: &[UserDataChange], visible: bool, cx: &mut Context<Self>) {
       let rows = &mut self.rows;
       let mut changed = apply_user_data(&mut rows.continue_watching, changes);
       changed |= apply_user_data(&mut rows.next_up, changes);
       changed |= apply_user_data(&mut rows.movies, changes);
       changed |= apply_user_data(&mut rows.series, changes);
       changed |= apply_user_data(&mut rows.featured, changes);
       for (_, items) in &mut rows.libraries {
           changed |= apply_user_data(items, changes);
       }
       if changed {
           cx.notify();
       }
       if visible {
           self.refresh(cx);
       } else {
           self.mark_stale();
       }
   }
   ```

   Use `|=` and not `||` so every row is patched.
3. **Movies/Series grid**, `src/library.rs`, in `impl LibraryView`:

   ```rust
   /// Server push: patches matching cards in place. An Episode or Season change can flip
   /// its Series' watched badge, which the push doesn't carry, so the Series grid reloads.
   pub fn apply_user_data(&mut self, changes: &[UserDataChange], visible: bool, cx: &mut Context<Self>) {
       if apply_user_data(&mut self.items, changes) {
           cx.notify();
       }
       let unknown = changes
           .iter()
           .any(|change| !self.items.iter().any(|item| item.id == change.item_id));
       if self.kind == Kind::Series && unknown && self.loaded_at.is_some() {
           if visible {
               self.refresh(cx);
           } else {
               self.mark_stale();
           }
       }
   }
   ```

   `self.loaded_at.is_some()` skips a grid that was never loaded (nothing to keep fresh). `Kind` needs `PartialEq`; it is already compared with `==` in this file.
4. **Search**, `src/search.rs`, in `impl SearchView`:

   ```rust
   /// Server push: patches matching results in place.
   pub fn apply_user_data(&mut self, changes: &[UserDataChange], cx: &mut Context<Self>) {
       let results = &mut self.results;
       let mut changed = apply_user_data(&mut results.movies, changes);
       changed |= apply_user_data(&mut results.series, changes);
       changed |= apply_user_data(&mut results.episodes, changes);
       if changed {
           cx.notify();
       }
   }
   ```

5. **Detail pages.** Add `mentions` to both views:
   - `src/movie.rs`: `/// Whether a pushed change concerns this page.` `pub fn mentions(&self, ids: &[String]) -> bool { ids.contains(&self.movie.id) }`
   - `src/series.rs`: true when `ids` contains `self.series.id`, any `self.seasons[..].id` or any `self.episodes[..].id`.
6. **Dispatch**, `src/app.rs`, `impl Main`:

   ```rust
   /// Server push: every view showing a changed item updates.
   fn apply_user_data(&self, changes: &[UserDataChange], cx: &mut App) {
       let home = self.tab_visible(Tab::Home, cx);
       let movies = self.tab_visible(Tab::Movies, cx);
       let series = self.tab_visible(Tab::Series, cx);
       self.home.update(cx, |view, cx| view.apply_user_data(changes, home, cx));
       self.movies.update(cx, |view, cx| view.apply_user_data(changes, movies, cx));
       self.series.update(cx, |view, cx| view.apply_user_data(changes, series, cx));
       self.search.update(cx, |view, cx| view.apply_user_data(changes, cx));
       let ids: Vec<String> = changes.iter().map(|change| change.item_id.clone()).collect();
       for view in &self.recent_movies {
           if view.read(cx).mentions(&ids) {
               view.update(cx, |view, cx| view.refresh(cx));
           }
       }
       for view in &self.recent_series {
           if view.read(cx).mentions(&ids) {
               view.update(cx, |view, cx| view.refresh(cx));
           }
       }
   }
   ```

   In `AppView::on_server_event`, replace the `UserDataChanged` part of the no-op arm with `ServerEvent::UserDataChanged(changes) => main.apply_user_data(&changes, cx),`.
7. Imports: `use crate::jellyfin::{UserDataChange, apply_user_data};` where needed (match each file's existing `use crate::jellyfin::{...}` line).
8. **Test** the Series-grid rule without GPUI: move the `unknown` computation into a free function in `library.rs`, `fn names_unknown(items: &[Item], changes: &[UserDataChange]) -> bool`, and add a `#[cfg(test)] mod tests` with `unknown_changes_are_detected`: items `a`, `b`; changes for `a` → false; changes for `a` and `z` → true; no changes → false.

## Done when

- [ ] Mark a Movie watched in Jellyfin's web UI while the Movies grid is open in tbis: its check badge appears within about a second, with no reload of the grid
- [ ] Same with Home open: the badge appears and, if the Movie was in Continue Watching, it leaves that row
- [ ] Play an Episode in tbis for a minute and stop: back on Home, it is in Continue Watching (from the push, not only from today's reload: check with a temporary log line in `HomeView::apply_user_data`, removed before finishing)
- [ ] A Series page that is open (or kept) refreshes when one of its Episodes is marked watched elsewhere
- [ ] Toggling watched on a detail page in tbis still behaves as before (no flicker back to the old state)
- [x] `cargo test unknown_changes` passes

**Check:** the gate in `PLAN.md`, then the runtime list above.
