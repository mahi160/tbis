use std::rc::Rc;

use std::time::Duration;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::browse::{self, Cursor, Key, Move, reveal_nested, step};
use crate::components::button::{VegaSize as _, ghost_button};
use crate::components::card;
use crate::components::episode::{episode_result, recent_query};
use crate::components::layout::{card_grid, centered, poster_columns, scroll_page};
use crate::components::list::{recent_list, stack};
use crate::components::section::section;
use crate::components::status::{Status, empty_panel, error_banner, inline_status};
use crate::config::HideSpoilers;
use crate::design::{gap, page};
use crate::freshness::Freshness;
use crate::jellyfin::{Api, Item, Kind, UserDataChange, apply_user_data_shared, blurred};
use crate::library::LibraryView;
use crate::nav::Nav;

const MIN_CHARS: usize = 2;
const DEBOUNCE: Duration = Duration::from_millis(250);
const PER_KIND: usize = 24;
const RECENT_MAX: usize = 10;

pub enum SearchEvent {
    /// A recent search was picked; the app puts it in the search field.
    Pick(String),
    /// Recent searches changed; the app saves them.
    RecentChanged(Vec<String>),
    /// The keyboard went up past the first result; the app focuses the field.
    Leave,
}

/// One server request per category, in section order.
const KINDS: [Kind; 3] = [Kind::Movie, Kind::Series, Kind::Episode];

/// Where a category's server request stands.
#[derive(Default)]
enum Fetch {
    /// Answered, or nothing asked (short query).
    #[default]
    Done,
    Pending,
    Failed(SharedString),
    /// Asked again; the last error stays up until the answer.
    Retrying(SharedString),
}

/// One section of results: local matches, then what the server adds.
#[derive(Default)]
struct Category {
    items: Vec<Rc<Item>>,
    fetch: Fetch,
    /// The items predate a change: the next answer, a retry's too, replaces them
    /// instead of adding to local matches.
    stale: bool,
    /// Kept with the category so a new query, which replaces it, cancels the retry.
    retry: Option<Task<()>>,
}

/// The keyboard's place in one section, and where its rows are on the page.
struct Browse {
    cursor: Cursor,
    rows: ScrollHandle,
    /// Cards per row, as last drawn.
    columns: usize,
}

impl Category {
    /// A failure keeps the items already shown.
    fn accept(&mut self, response: anyhow::Result<Vec<Item>>) {
        match response {
            Ok(server) => {
                let server = server.into_iter().map(Rc::new).collect();
                self.items = if std::mem::take(&mut self.stale) {
                    server
                } else {
                    merge(std::mem::take(&mut self.items), server)
                };
                self.fetch = Fetch::Done;
            }
            Err(err) => self.fetch = Fetch::Failed(format!("Search failed: {err}").into()),
        }
    }

    fn is_shown(&self) -> bool {
        !self.items.is_empty() || matches!(self.fetch, Fetch::Failed(_) | Fetch::Retrying(_))
    }

    fn apply_user_data(&mut self, changes: &[UserDataChange]) -> bool {
        apply_user_data_shared(&mut self.items, changes)
    }
}

pub struct SearchView {
    api: Api,
    /// Movies and Series libraries, matched locally while the server answers.
    local: [Entity<LibraryView>; 2],
    /// Newest first.
    recent: Vec<String>,
    query: String,
    /// In `KINDS` order.
    categories: [Category; 3],
    /// Same order as `categories`; outlives them, so Back lands on the same result.
    browse: [Browse; 3],
    /// Kept here so the position survives pages opened from the results; reset per query.
    scroll: ScrollHandle,
    /// Contains the recent list's controls; the app keeps Search open while focus is in it.
    recent_focus: FocusHandle,
    freshness: Freshness,
    /// Pushed while requests were out; their answers may predate it.
    pending_user_data: Vec<UserDataChange>,
    _search: Task<()>,
}

impl EventEmitter<Nav> for SearchView {}
impl EventEmitter<SearchEvent> for SearchView {}

impl SearchView {
    pub fn new(
        api: Api,
        local: [Entity<LibraryView>; 2],
        recent: Vec<String>,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            api,
            local,
            recent,
            query: String::new(),
            categories: Default::default(),
            browse: std::array::from_fn(|_| Browse {
                cursor: Cursor::new(cx),
                rows: ScrollHandle::new(),
                columns: 1,
            }),
            scroll: ScrollHandle::new(),
            recent_focus: cx.focus_handle(),
            freshness: Freshness::default(),
            pending_user_data: Vec::new(),
            _search: Task::ready(()),
        }
    }

    /// Debounced; a newer query cancels the pending or in-flight one, so stale results never land.
    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim().to_string();
        if query == self.query {
            return;
        }
        self.query = query.clone();
        self.scroll.set_offset(Point::default());
        for browse in &mut self.browse {
            browse.cursor.clear();
        }
        self.freshness.mark_loaded();
        if query.chars().count() < MIN_CHARS {
            self.categories = Default::default();
            self._search = Task::ready(());
            self.pending_user_data.clear();
            cx.notify();
            return;
        }
        let [movies, series] = self.local_matches(&query, cx);
        self.categories = [movies, series, Vec::new()].map(|items| Category {
            items,
            fetch: Fetch::Pending,
            ..Default::default()
        });
        self.load(query, cx);
    }

    pub fn mark_stale(&mut self) {
        self.freshness.mark_stale();
    }

    /// Refresh stale results without blanking them first.
    pub fn refresh_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.freshness.needs_reload(cx) {
            self.freshness.mark_loaded();
            if self.query.chars().count() >= MIN_CHARS {
                for category in &mut self.categories {
                    category.fetch = Fetch::Pending;
                    category.retry = None;
                    category.stale = true;
                }
                self.load(self.query.clone(), cx);
            }
        }
    }

    /// Asks for all three categories.
    fn load(&mut self, query: String, cx: &mut Context<Self>) {
        self.pending_user_data.clear();
        let api = self.api.clone();
        self._search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            // one task, so a newer query drops all three; each lands as it answers
            let fetch = |ix| {
                let (this, api, query) = (this.clone(), api.clone(), query.clone());
                Self::request(this, api, query, ix, cx.clone())
            };
            futures::join!(fetch(0), fetch(1), fetch(2));
        });
        cx.notify();
    }

    /// Asks the server for category `ix` and applies the answer.
    async fn request(this: WeakEntity<Self>, api: Api, query: String, ix: usize, mut cx: AsyncApp) {
        let response = api.search(&query, KINDS[ix], PER_KIND).await;
        this.update(&mut cx, |this, cx| {
            this.categories[ix].accept(response);
            this.categories[ix].apply_user_data(&this.pending_user_data);
            cx.notify();
        })
        .ok();
    }

    /// Asks one failed category again; a retry already running ignores this.
    fn retry(&mut self, ix: usize, cx: &mut Context<Self>) {
        if !self.loading() {
            self.pending_user_data.clear();
        }
        let category = &mut self.categories[ix];
        let Fetch::Failed(error) = &category.fetch else {
            return;
        };
        category.fetch = Fetch::Retrying(error.clone());
        let (api, query) = (self.api.clone(), self.query.clone());
        category.retry = Some(cx.spawn(async move |this, cx| {
            Self::request(this, api, query, ix, cx.clone()).await;
        }));
        cx.notify();
    }

    /// Where the keyboard enters the results: the first section that has any.
    pub fn first_result(&self) -> Option<&FocusHandle> {
        let ix = self.categories.iter().position(|c| !c.items.is_empty())?;
        Some(self.browse[ix].cursor.focus_handle())
    }

    fn cursor_index(&self, ix: usize) -> Option<usize> {
        let items = self.categories[ix].items.iter().map(|i| i.id.as_str());
        self.browse[ix].cursor.index(items)
    }

    fn key(&mut self, ix: usize, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(at) = self.cursor_index(ix) else {
            return;
        };
        let items = &self.categories[ix].items;
        match key {
            Key::Move(to) => {
                let columns = self.browse[ix].columns;
                if let Some(next) = step(at, items.len(), columns, to) {
                    self.browse[ix].cursor.set(&items[next].id, next);
                } else {
                    let filled = |i: &usize| !self.categories[*i].items.is_empty();
                    let section = match to {
                        Move::Up => (0..ix).rev().find(filled),
                        Move::Down => (ix + 1..self.categories.len()).find(filled),
                        Move::Left | Move::Right => return,
                    };
                    match section {
                        Some(section) => {
                            let cursor = &mut self.browse[section].cursor;
                            cursor.reveal_next();
                            cursor.focus_handle().focus(window, cx);
                        }
                        None if matches!(to, Move::Up) => cx.emit(SearchEvent::Leave),
                        None => return,
                    }
                }
                cx.notify();
            }
            Key::Open => cx.emit(Nav::Open(Item::clone(&items[at]))),
            Key::Play => cx.emit(Nav::Play(Item::clone(&items[at]))),
        }
    }

    /// Category `ix`'s results as one Tab stop.
    fn browsable(&self, ix: usize, body: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity().downgrade();
        // a section with only its error has nothing to stop Tab on
        if self.categories[ix].items.is_empty() {
            return body.into_any_element();
        }
        browse::group(
            ("search-browse", ix),
            &self.browse[ix].cursor,
            move |key, window, cx| {
                this.update(cx, |this, cx| this.key(ix, key, window, cx))
                    .ok();
            },
        )
        .child(body)
        .into_any_element()
    }

    fn loading(&self) -> bool {
        self.categories
            .iter()
            .any(|c| matches!(c.fetch, Fetch::Pending | Fetch::Retrying(_)))
    }

    /// Server push: patch matching results in place.
    pub fn apply_user_data(&mut self, changes: &[UserDataChange], cx: &mut Context<Self>) {
        if self.loading() {
            self.pending_user_data.extend_from_slice(changes);
        }
        let mut changed = false;
        for category in &mut self.categories {
            changed |= category.apply_user_data(changes);
        }
        if changed {
            cx.notify();
        }
    }

    pub fn has_recent(&self) -> bool {
        !self.recent.is_empty()
    }

    pub fn recent_focus(&self) -> &FocusHandle {
        &self.recent_focus
    }

    /// Moves the current query to the front of recent searches.
    pub fn remember(&mut self, cx: &mut Context<Self>) {
        if self.query.chars().count() < MIN_CHARS {
            return;
        }
        let query = self.query.clone();
        let lower = query.to_lowercase();
        self.recent.retain(|r| r.to_lowercase() != lower);
        self.recent.insert(0, query);
        self.recent.truncate(RECENT_MAX);
        cx.emit(SearchEvent::RecentChanged(self.recent.clone()));
    }

    /// Movie and Series name matches among already-loaded library items; Episodes are
    /// never loaded.
    fn local_matches(&self, query: &str, cx: &App) -> [Vec<Rc<Item>>; 2] {
        let needle = query.to_lowercase();
        self.local.each_ref().map(|library| {
            library
                .read(cx)
                .name_matches(&needle)
                .take(PER_KIND)
                .cloned()
                .collect()
        })
    }

    fn recent_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let clear = ghost_button("clear-recent", "Clear", cx)
            .xs()
            .on_click(cx.listener(|this, _, _, cx| {
                this.recent.clear();
                cx.emit(SearchEvent::RecentChanged(Vec::new()));
                cx.notify();
            }));
        let rows = self.recent.iter().enumerate().map(|(ix, query)| {
            let query = query.clone();
            recent_query(("recent", ix), query.clone().into(), cx).on_click(cx.listener(
                move |_, _: &ClickEvent, _, cx| cx.emit(SearchEvent::Pick(query.clone())),
            ))
        });
        recent_list(&self.recent_focus, clear, rows)
    }

    fn poster_section(
        &self,
        title: &'static str,
        note: Option<AnyElement>,
        ix: usize,
        (columns, card_width): (usize, Pixels),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items = &self.categories[ix].items;
        let focused = self
            .cursor_index(ix)
            .filter(|_| self.browse[ix].cursor.shown(window));
        let mut cards = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            let [on_open, on_play] = browse::picks(
                move |this: &mut Self| &mut this.browse[ix].cursor,
                at,
                Rc::clone(item),
                cx,
            );
            let slot = card::CardSlot {
                width: card_width,
                focused: focused == Some(at),
            };
            cards.push(card::poster_card(
                &self.api, item, slot, on_play, on_open, window, cx,
            ));
        }
        let grid = card_grid(cards, columns)
            .id(("search-rows", ix))
            .track_scroll(&self.browse[ix].rows);
        let grid = self.browsable(ix, grid, cx);
        self.result_section(title, note, ix, grid, cx)
    }

    fn episode_section(
        &self,
        note: Option<AnyElement>,
        ix: usize,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let items = &self.categories[ix].items;
        let focused = self
            .cursor_index(ix)
            .filter(|_| self.browse[ix].cursor.shown(window));
        let spoilers = *cx.global::<HideSpoilers>();
        let mut rows = Vec::with_capacity(items.len());
        for (at, item) in items.iter().enumerate() {
            let spoiler = spoilers.hides(item);
            let still = self
                .api
                .poster_url(item)
                .map(|url| if spoiler { blurred(&url) } else { url });
            // an Episode result has no play button
            let [open, _] = browse::picks(
                move |this: &mut Self| &mut this.browse[ix].cursor,
                at,
                Rc::clone(item),
                cx,
            );
            rows.push(episode_result(
                item.id.clone(),
                still,
                item.series_name.clone().unwrap_or_default(),
                item.episode_label(),
                focused == Some(at),
                open,
                cx,
            ));
        }
        let rows = stack(rows)
            .id(("search-rows", ix))
            .track_scroll(&self.browse[ix].rows);
        let rows = self.browsable(ix, rows, cx);
        self.result_section("Episodes", note, ix, rows, cx)
    }

    /// Category `ix`'s section, with its error and Retry above the items.
    fn result_section(
        &self,
        title: &'static str,
        note: Option<AnyElement>,
        ix: usize,
        body: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let failure = match &self.categories[ix].fetch {
            Fetch::Failed(error) => Some((error.clone(), false)),
            Fetch::Retrying(error) => Some((error.clone(), true)),
            _ => None,
        };
        let banner = failure.map(|(error, retrying)| {
            let retry = cx.listener(move |this, _: &ClickEvent, _, cx| this.retry(ix, cx));
            error_banner(error, Box::new(retry), retrying, cx)
        });
        // the id keeps each section's Retry button distinct
        let body = v_flex()
            .id(title)
            .gap(gap::item())
            .children(banner)
            .child(body);
        section(title, note, body)
    }
}

/// A server item replaces its match where it sits (no layout jump), so watched state and
/// progress are fresh; unseen ones append once.
fn merge(mut shown: Vec<Rc<Item>>, server: Vec<Rc<Item>>) -> Vec<Rc<Item>> {
    for item in server {
        match shown.iter_mut().find(|s| s.id == item.id) {
            Some(stale) => *stale = item,
            None => shown.push(item),
        }
    }
    shown
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = poster_columns(window);
        for (ix, kind) in KINDS.into_iter().enumerate() {
            let columns = if kind == Kind::Episode { 1 } else { grid.0 };
            self.browse[ix].columns = columns;
            if self.browse[ix].cursor.take_reveal(window)
                && let Some(at) = self.cursor_index(ix)
            {
                reveal_nested(&self.scroll, &self.browse[ix].rows, at / columns, page());
            }
        }
        let short = self.query.chars().count() < MIN_CHARS;
        let [movies, series, episodes] = &self.categories;
        let loading = self
            .categories
            .iter()
            .any(|c| matches!(c.fetch, Fetch::Pending));
        let has_items = self.categories.iter().any(|c| !c.items.is_empty());
        let message = if short && self.query.is_empty() && self.has_recent() {
            None
        } else if short {
            Some("Type at least 2 characters".into())
        } else if !has_items && loading {
            Some("Searching…".into())
        } else {
            None
        };
        let status = message.map(Status::Empty);
        // a failed category is shown, so it never reads as no matches
        let no_results = !short && !loading && !self.categories.iter().any(Category::is_shown);
        // beside results the note shares the first heading's row, so nothing moves
        // when it clears
        let pending = (loading && has_items).then(|| Status::Empty("Searching…".into()));
        let mut note = inline_status(pending, cx);

        let mut sections = Vec::new();
        if self.query.is_empty() && self.has_recent() {
            sections.push(self.recent_section(cx));
        }
        if movies.is_shown() {
            sections.push(self.poster_section("Movies", note.take(), 0, grid, window, cx));
        }
        if series.is_shown() {
            sections.push(self.poster_section("Series", note.take(), 1, grid, window, cx));
        }
        if episodes.is_shown() {
            sections.push(self.episode_section(note.take(), 2, window, cx));
        }

        scroll_page("search")
            .track_scroll(&self.scroll)
            .gap(gap::group())
            .children(inline_status(status, cx))
            .when(no_results, |this| {
                this.child(
                    centered(empty_panel(
                        format!("No matches for \u{201c}{}\u{201d}", self.query.trim()).into(),
                        cx,
                    ))
                    .flex_1(),
                )
            })
            .children(sections)
            .size_full()
    }
}

#[cfg(test)]
mod tests {
    use super::{Category, DEBOUNCE, Fetch, Item, Key, SearchView, merge};
    use crate::config::{HideSpoilers, LibraryGrouping};
    use crate::jellyfin::{Api, Kind, Session, Sort};
    use crate::library::LibraryView;
    use crate::nav::Nav;
    use gpui_kit::component::Root;
    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, Entity, TestAppContext};
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    fn item(id: &str) -> Rc<Item> {
        let mut item = Item::default();
        item.id = id.into();
        Rc::new(item)
    }

    /// A Search page over a server matching the Movies named in `found`; `None` fails it.
    fn open(found: &Found, cx: &mut TestAppContext) -> Entity<SearchView> {
        let answers = found.clone();
        let http = FakeHttpClient::create(move |request| {
            let movies = request.uri().query().unwrap().contains("=Movie");
            let ids = answers.lock().unwrap().clone();
            async move {
                let (status, items) = match ids {
                    Some(ids) if movies => (200, ids),
                    Some(_) => (200, Vec::new()),
                    None => (500, Vec::new()),
                };
                let items: Vec<_> = (items.iter())
                    .map(|id| serde_json::json!({"Id": id, "Name": id}))
                    .collect();
                let body = serde_json::json!({ "Items": items }).to_string();
                let body = AsyncBody::from(body);
                Ok(Response::builder().status(status).body(body)?)
            }
        });
        let session = Session {
            server: "http://jellyfin.test".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        let (expired, _) = futures::channel::mpsc::unbounded();
        let server = session.server.clone();
        let api = Api::new(http, session, server, "device".into(), expired);
        cx.new(|cx| {
            let local = [Kind::Movie, Kind::Series].map(|kind| {
                let grouping = LibraryGrouping::default();
                cx.new(|cx| LibraryView::new(kind, api.clone(), Sort::default(), grouping, cx))
            });
            SearchView::new(api.clone(), local, Vec::new(), cx)
        })
    }

    type Found = Arc<Mutex<Option<Vec<&'static str>>>>;

    #[gpui_kit::test]
    fn an_unwatched_episode_result_asks_only_for_a_blurred_still(cx: &mut TestAppContext) {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = asked.clone();
        let http = FakeHttpClient::create(move |request| {
            seen.lock().unwrap().push(request.uri().to_string());
            async { Ok(Response::builder().body(AsyncBody::empty())?) }
        });
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
            cx.set_http_client(http);
            cx.set_global(HideSpoilers(true));
        });
        let view = open(&Found::default(), cx);
        let episode: Item = serde_json::from_value(serde_json::json!({
            "Id": "e", "Name": "Twist", "Type": "Episode", "ImageTags": {"Primary": "still"},
        }))
        .unwrap();
        view.update(cx, |view, _| {
            view.categories[2].items = vec![Rc::new(episode)];
        });
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
        cx.run_until_parked();
        let asked = asked.lock().unwrap();
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|url| url.contains("&blur=")), "{asked:?}");
    }

    #[gpui_kit::test]
    fn space_plays_an_episode_result_and_enter_opens_it(cx: &mut TestAppContext) {
        cx.update(gpui_kit::init);
        let view = open(&Found::default(), cx);
        view.update(cx, |view, _| view.categories[2].items = vec![item("e")]);
        let navs = Arc::new(Mutex::new(Vec::new()));
        let seen = navs.clone();
        cx.update(|cx| {
            cx.subscribe(&view, move |_, nav: &Nav, _| {
                seen.lock().unwrap().push(match nav {
                    Nav::Open(item) => format!("open:{}", item.id),
                    Nav::Play(item) => format!("play:{}", item.id),
                    _ => "other".into(),
                });
            })
            .detach();
        });
        let cx = cx.add_empty_window();
        cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.key(2, Key::Play, window, cx);
                view.key(2, Key::Open, window, cx);
            })
        });
        assert_eq!(*navs.lock().unwrap(), ["play:e", "open:e"]);
    }

    #[gpui_kit::test]
    fn retrying_a_failed_refresh_still_drops_removed_results(cx: &mut TestAppContext) {
        let found: Found = Arc::new(Mutex::new(Some(vec!["a", "b"])));
        let view = open(&found, cx);
        let settle = |cx: &mut TestAppContext| {
            cx.executor().advance_clock(DEBOUNCE);
            cx.run_until_parked();
        };
        let movies = |cx: &mut TestAppContext| {
            view.read_with(cx, |view, _| {
                let items = view.categories[0].items.iter();
                items.map(|item| item.id.clone()).collect::<Vec<_>>()
            })
        };
        view.update(cx, |view, cx| view.set_query("show", cx));
        settle(cx);
        assert_eq!(movies(cx), ["a", "b"]);

        for after in [vec!["b"], Vec::new()] {
            *found.lock().unwrap() = None;
            view.update(cx, |view, cx| {
                view.mark_stale();
                view.refresh_if_stale(cx);
            });
            settle(cx);
            *found.lock().unwrap() = Some(after.clone());
            view.update(cx, |view, cx| view.retry(0, cx));
            cx.run_until_parked();
            assert_eq!(movies(cx), after);
        }
    }

    #[test]
    fn merge_keeps_shown_order_and_skips_duplicates() {
        let merged = merge(
            vec![item("b"), item("a")],
            vec![item("a"), item("c"), item("b")],
        );
        assert_eq!(ids(&merged), ["b", "a", "c"]);
    }

    fn ids(items: &[Rc<Item>]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    fn watched(id: &str, position: i64) -> Rc<Item> {
        let mut item = Item::default();
        item.id = id.into();
        item.user_data.played = true;
        item.user_data.playback_position_ticks = position;
        Rc::new(item)
    }

    #[test]
    fn a_server_item_replaces_its_local_match_at_the_same_index() {
        let merged = merge(
            vec![item("a"), item("b"), item("local")],
            vec![watched("b", 7)],
        );
        assert_eq!(ids(&merged), ["a", "b", "local"]);
        assert!(merged[1].user_data.played);
        assert_eq!(merged[1].user_data.playback_position_ticks, 7);
        assert!(!merged[0].user_data.played && !merged[2].user_data.played);
    }

    #[test]
    fn duplicate_server_ids_make_one_card_with_the_later_metadata() {
        let merged = merge(
            vec![item("a")],
            vec![item("b"), watched("a", 1), watched("b", 2), watched("a", 3)],
        );
        assert_eq!(ids(&merged), ["a", "b"]);
        assert_eq!(merged[0].user_data.playback_position_ticks, 3);
        assert_eq!(merged[1].user_data.playback_position_ticks, 2);
    }

    #[test]
    fn a_failed_category_keeps_its_matches_and_an_answer_clears_the_failure() {
        let mut category = Category {
            items: vec![item("local")],
            fetch: Fetch::Pending,
            ..Default::default()
        };
        category.accept(Err(anyhow::anyhow!("offline")));
        assert_eq!(ids(&category.items), ["local"]);
        assert!(matches!(&category.fetch, Fetch::Failed(e) if e.contains("offline")));

        category.accept(Ok(vec![Item::clone(&item("server"))]));
        assert_eq!(ids(&category.items), ["local", "server"]);
        assert!(matches!(category.fetch, Fetch::Done));
    }

    #[test]
    fn a_category_with_nothing_is_shown_only_while_it_has_an_error() {
        let mut category = Category::default();
        assert!(!category.is_shown());
        category.accept(Err(anyhow::anyhow!("offline")));
        assert!(category.is_shown());
        category.accept(Ok(Vec::new()));
        assert!(!category.is_shown());
    }
}
