# 06 — Apply `LibraryChanged` and reconnects

**What to build:** Two more server signals:

- **`LibraryChanged`** (items added, removed or updated, e.g. a new Episode, a scan finishing, metadata edited): Home and the Movies/Series grids reload, once per burst, and only when on screen; hidden ones are marked stale and reload on their next visit. Open or kept detail pages that show a named item refresh.
- **Reconnected** (`ServerEvent::Connected { reconnected: true }`): while the socket was down, changes may have been missed, so treat everything as stale: the visible page reloads, the rest reload on their next visit, and kept detail pages that are not on the stack are dropped.

**Model:** haiku

**Blocked by:** 05.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. Real-server scans and outage recovery were not exercised. The burst timer lives in `Main` so it can recheck visibility before firing.

**Read first:** `PLAN.md` → "Facts worth knowing" (`LibraryChanged`: batched, a scan sends several), `src/jellyfin/socket.rs` (`LibraryChange`), `src/app.rs` (`fn on_server_event`, `Main::apply_user_data` and `Main::tab_visible` from ticket 05, `Main::refresh_visible`, `recent_movies` / `recent_series`), `src/home.rs` (`fn countdown`: the timer pattern to copy; `fn refresh`, `fn mark_stale`), `src/library.rs` (`fn refresh`, `fn mark_stale`), `src/movie.rs` / `src/series.rs` (`fn mentions` from ticket 05).

## Steps

1. **Coalesce bursts.** In both `HomeView` (`src/home.rs`) and `LibraryView` (`src/library.rs`):
   1. Add a field `/// Pending reload after a burst of server pushes; replacing it restarts the wait.` `_soon: Task<()>,` initialised to `Task::ready(())` in `new`.
   2. Add a module constant: `/// Quiet time after a server push before reloading, so a library scan's bursts reload once.` `const PUSH_SETTLE: Duration = Duration::from_secs(2);` (`library.rs` already imports `Duration`; check `home.rs` does too.)
   3. Add:

      ```rust
      /// Reloads once the server's pushes have paused for `PUSH_SETTLE`.
      pub fn refresh_soon(&mut self, cx: &mut Context<Self>) {
          self._soon = cx.spawn(async move |this, cx| {
              cx.background_executor().timer(PUSH_SETTLE).await;
              this.update(cx, |this, cx| this.refresh(cx)).ok();
          });
      }
      ```

      This is the same `cx.spawn` + `background_executor().timer` pattern `HomeView::countdown` uses; copy its exact form if it differs.
   4. In `mark_stale`, also cancel a pending reload: `self._soon = Task::ready(());` (the next visit reloads anyway).
2. **`LibraryChanged`**, `src/app.rs`, `impl Main`:

   ```rust
   /// Server push: items were added, removed or updated.
   fn apply_library_change(&self, change: &LibraryChange, cx: &mut App) {
       let home = self.tab_visible(Tab::Home, cx);
       let movies = self.tab_visible(Tab::Movies, cx);
       let series = self.tab_visible(Tab::Series, cx);
       self.home.update(cx, |view, cx| {
           if home { view.refresh_soon(cx) } else { view.mark_stale() }
       });
       self.movies.update(cx, |view, cx| {
           if movies { view.refresh_soon(cx) } else { view.mark_stale() }
       });
       self.series.update(cx, |view, cx| {
           if series { view.refresh_soon(cx) } else { view.mark_stale() }
       });
       for view in &self.recent_movies {
           if view.read(cx).mentions(&change.ids) {
               view.update(cx, |view, cx| view.refresh(cx));
           }
       }
       for view in &self.recent_series {
           if view.read(cx).mentions(&change.ids) {
               view.update(cx, |view, cx| view.refresh(cx));
           }
       }
   }
   ```

   A `SeriesView` should also refresh when a new Episode is added to it. The new Episode's id is not on the page yet, but its Season or Series id is in `FoldersAddedTo` or `ItemsUpdated`, which `LibraryChange::ids` includes, so `mentions` (Series, Season and Episode ids) already catches it. If testing shows otherwise, write what the message contained under Status.
3. **Reconnect**, `impl Main`:

   ```rust
   /// Socket came back: pushes may have been missed while it was down.
   fn resync(&mut self, cx: &mut App) {
       let on_stack = |id| self.details.iter().any(|detail| detail.view.entity_id() == id);
       let movies: Vec<_> = self.recent_movies.iter().filter(|v| on_stack(v.entity_id())).cloned().collect();
       let series: Vec<_> = self.recent_series.iter().filter(|v| on_stack(v.entity_id())).cloned().collect();
       self.recent_movies = movies;
       self.recent_series = series;
       self.refresh_visible(cx);
   }
   ```

   `refresh_visible` already marks all three tabs stale and reloads the visible tab or the top detail page. Write the filtering in whatever form satisfies the borrow checker; the behaviour is: keep only kept views that are currently on the detail stack.
4. In `AppView::on_server_event`:

   ```rust
   match event {
       ServerEvent::Connected { reconnected } => {
           main.live = true;
           if reconnected {
               main.resync(cx);
           }
       }
       ServerEvent::Disconnected => main.live = false,
       ServerEvent::UserDataChanged(changes) => main.apply_user_data(&changes, cx),
       ServerEvent::LibraryChanged(change) => main.apply_library_change(&change, cx),
   }
   ```

## Done when

- [ ] Add a Movie file to a Library and scan it in Jellyfin's dashboard while the Movies grid is open: it appears without pressing anything, after one reload (watch the request log or a temporary log line in `LibraryView::refresh`; remove the line before finishing)
- [ ] A full Library scan with the Movies grid open reloads it a few times at most, not once per message
- [ ] With Settings open during the scan, going back to Movies reloads once (it was marked stale)
- [ ] An open Series page shows a newly added Episode after the scan
- [ ] Stop the server for 10 s, mark something watched from another device after it restarts, then wait for tbis to reconnect: the visible page reloads and shows the change

**Check:** the gate in `PLAN.md`, then the runtime list above.
