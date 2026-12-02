# 07 — Stop reloading on navigation while live

**What to build:** With tickets 05 and 06, every change on the server reaches the views that show it. While the socket is up (`Main::live`), the remaining reloads are therefore redundant; remove them:

- **Back** from a detail page and **closing the Player** no longer reload; the page underneath shows what it has, reloading only if a push marked it stale.
- **Tab visits** reload only when the tab was never loaded or a push marked it stale, not because 60 s passed.
- **Reopening a kept detail page** (ticket 04) shows it without a background refresh.

While the socket is down (`live == false`: server behind a proxy that blocks WebSockets, network drop), keep today's behaviour exactly: it is the fallback that keeps data correct without pushes.

**Model:** haiku

**Blocked by:** 06.

**Status:** done (runtime unverified). The navigation-only snapshot passed `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and all 127 tests. No-request navigation and the proxy-blocked fallback were not exercised against a real server.

**Read first:** `src/app.rs` (`Main::refresh_visible`, `Main::refresh_tab_if_stale`, `fn select_tab`, the `Nav::Back` arm of `fn on_nav`, `fn close_player`, `fn open_movie`, `fn open_series`, `Main::live`), `src/home.rs` and `src/library.rs` (`fn refresh_if_stale`, `fn mark_stale`, `loaded_at`), `.scratch/roadmap/issues/18-tabs-reload-when-stale.md` (why the 60 s rule exists: without pushes it was the only way to notice changes).

## Steps

1. **Tab visits.** In both `HomeView::refresh_if_stale` and `LibraryView::refresh_if_stale`, add a `live: bool` parameter and change the rule:

   ```rust
   /// Reloads when never loaded or marked stale; without server push (`live` false),
   /// also when the data is over a minute old.
   pub fn refresh_if_stale(&mut self, live: bool, cx: &mut Context<Self>) {
       const FRESH_FOR: Duration = Duration::from_secs(60);
       let fresh = match self.loaded_at {
           None => false,
           Some(_) if live => true,
           Some(at) => at.elapsed() < FRESH_FOR,
       };
       if !fresh {
           self.refresh(cx);
       }
   }
   ```

   In `Main::refresh_tab_if_stale`, pass `self.live` to each call.
2. **Back and Player close.** In `impl Main`, add:

   ```rust
   /// After leaving a page or the Player. Live: pushes kept everything current, so only a
   /// tab a push marked stale reloads. Otherwise reload what is now on screen.
   fn refresh_after_leaving(&self, cx: &mut App) {
       if !self.live {
           self.refresh_visible(cx);
       } else if self.details.is_empty() {
           self.refresh_tab_if_stale(cx);
       }
   }
   ```

   In the `Nav::Back` arm of `on_nav` and in `fn close_player`, replace `main.refresh_visible(cx);` with `main.refresh_after_leaving(cx);`. Leave `resync` (ticket 06) calling `refresh_visible`.
3. **Kept detail pages.** In `fn open_movie` and `fn open_series`, the reuse branch from ticket 04 refreshes unconditionally. Make it `if !main.live { view.update(cx, |view, cx| view.refresh(cx)); }` and update its comment to `// live: pushes kept it current; otherwise refresh in the background`.
4. Update the doc comment of `Main::refresh_visible` if it now reads wrong (it is called from `refresh_after_leaving` and `resync`).
5. In `.scratch/roadmap/issues/18-tabs-reload-when-stale.md`, append one line under **Status**: `Superseded while the server socket is up by .scratch/instant-navigation (ticket 07); the 60 s rule remains the fallback.`

## Done when

With the socket up (log shows `server socket connected`):

- [ ] Home → Settings → Back: no request is sent (check the Jellyfin server log, or a temporary log line in `HomeView::refresh` and `LibraryView::refresh`, removed before finishing)
- [ ] Home → a Movie → Back: no request
- [ ] Home → Movies → wait 2 minutes → Home: no request
- [ ] Mark a Movie watched on its detail page, Back to Home: Home reloads once (the push marked it stale or it was visible when the push arrived) and the Movie shows watched
- [ ] Play something for a minute, close the Player: Continue Watching shows it within about a second
- [ ] Reopen a kept Movie page: no request

With the socket blocked (e.g. temporarily make `socket_url` return `None`, or block `/socket` at a reverse proxy; undo afterwards):

- [ ] Back, Player close, tab visits and reopened detail pages reload exactly as before this plan

**Check:** the gate in `PLAN.md`, then both runtime lists above.
