use std::time::Duration;

use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::button::{VegaSize as _, ghost_button};
use crate::components::episode::{episode_result, recent_query};
use crate::components::image_cache::{LruImages, lru_images};
use crate::components::layout::{card_grid, centered, header_row, poster_columns, scroll_page};
use crate::components::section::section;
use crate::components::status::{Status, empty_panel, inline_status};
use crate::components::typography::section_heading;
use crate::components::{OnClick, card};
use crate::design::{gap, size};
use crate::freshness::Freshness;
use crate::jellyfin::{Api, Item, Kind, UserDataChange, apply_user_data};
use crate::library::LibraryView;
use crate::nav::Nav;

const MIN_CHARS: usize = 2;
const DEBOUNCE: Duration = Duration::from_millis(250);
const PER_KIND: usize = 24;
const RECENT_MAX: usize = 10;
// three sections of up to 24 cards, with room to scroll back
const IMAGES_KEPT: usize = 120;

pub enum SearchEvent {
    /// A recent search was picked; the app puts it in the search field.
    Pick(String),
    /// Recent searches changed; the app saves them.
    RecentChanged(Vec<String>),
}

#[derive(Default)]
struct Results {
    movies: Vec<Item>,
    series: Vec<Item>,
    episodes: Vec<Item>,
}

impl Results {
    fn is_empty(&self) -> bool {
        self.movies.is_empty() && self.series.is_empty() && self.episodes.is_empty()
    }

    fn apply_user_data(&mut self, changes: &[UserDataChange]) -> bool {
        let mut changed = apply_user_data(&mut self.movies, changes);
        changed |= apply_user_data(&mut self.series, changes);
        changed |= apply_user_data(&mut self.episodes, changes);
        changed
    }
}

pub struct SearchView {
    api: Api,
    /// Movies and Series libraries, matched locally while the server answers.
    local: [Entity<LibraryView>; 2],
    /// Newest first.
    recent: Vec<String>,
    query: String,
    results: Results,
    images: Entity<LruImages>,
    loading: bool,
    freshness: Freshness,
    pending_user_data: Vec<UserDataChange>,
    error: Option<SharedString>,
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
            results: Results::default(),
            images: cx.new(|cx| LruImages::new(IMAGES_KEPT, cx)),
            loading: false,
            freshness: Freshness::default(),
            pending_user_data: Vec::new(),
            error: None,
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
        self.freshness.mark_loaded();
        self.error = None;
        if query.chars().count() < MIN_CHARS {
            self.results = Results::default();
            self.loading = false;
            self._search = Task::ready(());
            self.pending_user_data.clear();
            cx.notify();
            return;
        }
        self.results = self.local_matches(&query, cx);
        self.load(query, false, cx);
    }

    pub fn mark_stale(&mut self) {
        self.freshness.mark_stale();
    }

    /// Refresh stale results without blanking them first.
    pub fn refresh_if_stale(&mut self, cx: &mut Context<Self>) {
        if self.freshness.needs_reload(cx) {
            self.freshness.mark_loaded();
            if self.query.chars().count() >= MIN_CHARS {
                self.load(self.query.clone(), true, cx);
            }
        }
    }

    fn load(&mut self, query: String, replace: bool, cx: &mut Context<Self>) {
        self.pending_user_data.clear();
        self.loading = true;
        let api = self.api.clone();
        self._search = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            let (movies, series, episodes) = futures::join!(
                api.search(&query, Kind::Movie, PER_KIND),
                api.search(&query, Kind::Series, PER_KIND),
                api.search(&query, Kind::Episode, PER_KIND),
            );
            this.update(cx, |this, cx| {
                this.loading = false;
                let pending = std::mem::take(&mut this.pending_user_data);
                match (movies, series, episodes) {
                    (Ok(movies), Ok(series), Ok(episodes)) => {
                        let shown = std::mem::take(&mut this.results);
                        let mut results = if replace {
                            Results {
                                movies,
                                series,
                                episodes,
                            }
                        } else {
                            Results {
                                movies: merge(shown.movies, movies),
                                series: merge(shown.series, series),
                                episodes: merge(shown.episodes, episodes),
                            }
                        };
                        results.apply_user_data(&pending);
                        this.error = None;
                        this.results = results;
                    }
                    (Err(err), _, _) | (_, Err(err), _) | (_, _, Err(err)) => {
                        this.error = Some(format!("Search failed: {err}").into());
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    /// Server push: patch matching results in place.
    pub fn apply_user_data(&mut self, changes: &[UserDataChange], cx: &mut Context<Self>) {
        if self.loading {
            self.pending_user_data.extend_from_slice(changes);
        }
        if self.results.apply_user_data(changes) {
            cx.notify();
        }
    }

    pub fn has_recent(&self) -> bool {
        !self.recent.is_empty()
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

    /// Name matches among already-loaded library items; no Episodes (never loaded).
    fn local_matches(&self, query: &str, cx: &App) -> Results {
        let needle = query.to_lowercase();
        let find = |library: &Entity<LibraryView>| {
            library
                .read(cx)
                .name_matches(&needle)
                .take(PER_KIND)
                .cloned()
                .collect()
        };
        Results {
            movies: find(&self.local[0]),
            series: find(&self.local[1]),
            episodes: Vec::new(),
        }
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
            recent_query(("recent", ix), query.clone().into(), cx)
                // mouse down, not click: focus leaving the search field on press
                // hides this list before a click could complete
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |_, _, _, cx| cx.emit(SearchEvent::Pick(query.clone()))),
                )
        });
        v_flex()
            .max_w(size::list_max_w())
            .gap(gap::item())
            .child(header_row(section_heading("Recent searches"), clear))
            .children(rows)
            .into_any_element()
    }

    fn poster_section(
        &self,
        title: &'static str,
        items: &[Item],
        (columns, card_width): (usize, Pixels),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut cards = Vec::with_capacity(items.len());
        for item in items {
            let item_ = item.clone();
            let on_click: OnClick = Box::new(
                cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Nav::Open(item_.clone()))),
            );
            let item_ = item.clone();
            let on_play: OnClick = Box::new(
                cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Nav::Play(item_.clone()))),
            );
            cards.push(card::poster_card(
                &self.api, item, card_width, on_play, on_click, cx,
            ));
        }
        section(title, card_grid(cards, columns))
    }

    fn episode_section(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut rows = Vec::with_capacity(self.results.episodes.len());
        for item in &self.results.episodes {
            let open = {
                let item = item.clone();
                cx.listener(move |_, _: &ClickEvent, _, cx| cx.emit(Nav::Open(item.clone())))
            };
            rows.push(episode_result(
                item.id.clone(),
                self.api.poster_url(item),
                item.series_name.clone().unwrap_or_default(),
                item.episode_label(),
                Box::new(open),
                cx,
            ));
        }
        section("Episodes", v_flex().gap(gap::item()).children(rows))
    }
}

/// `shown` kept in place (no layout jump), then server items not already shown.
fn merge(mut shown: Vec<Item>, server: Vec<Item>) -> Vec<Item> {
    for item in server {
        if !shown.iter().any(|s| s.id == item.id) {
            shown.push(item);
        }
    }
    shown
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = poster_columns(window);
        let short = self.query.chars().count() < MIN_CHARS;
        let message = if short && self.query.is_empty() && self.has_recent() {
            None
        } else if short {
            Some("Type at least 2 characters".into())
        } else if self.results.is_empty() && self.loading {
            Some("Searching…".into())
        } else {
            None
        };
        let status = Status::pick(self.error.clone(), false, message);
        let no_results = status.is_none() && !short && self.results.is_empty();

        let mut sections = Vec::new();
        if self.query.is_empty() && self.has_recent() {
            sections.push(self.recent_section(cx));
        }
        if !self.results.movies.is_empty() {
            sections.push(self.poster_section("Movies", &self.results.movies, grid, cx));
        }
        if !self.results.series.is_empty() {
            sections.push(self.poster_section("Series", &self.results.series, grid, cx));
        }
        if !self.results.episodes.is_empty() {
            sections.push(self.episode_section(cx));
        }

        // the view owns the cache, so reopening Search shows images at once
        image_cache(lru_images(&self.images)).size_full().child(
            scroll_page("search")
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
                .children(sections),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{Item, merge};

    fn item(id: &str) -> Item {
        let mut item = Item::default();
        item.id = id.into();
        item
    }

    #[test]
    fn merge_keeps_shown_order_and_skips_duplicates() {
        let merged = merge(
            vec![item("b"), item("a")],
            vec![item("a"), item("c"), item("b")],
        );
        let ids: Vec<&str> = merged.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["b", "a", "c"]);
    }
}
