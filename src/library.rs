use std::borrow::Borrow;
use std::ops::Range;
use std::rc::Rc;

use gpui_kit::component::v_flex;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::browse::{self, Cursor, Key, step};
use crate::components::button::menu_button;
use crate::components::card::{CardSlot, poster_card};
use crate::components::image_cache::{LruImages, lru_images};
use crate::components::layout::{counted_title, grid_row, grow, header_row, poster_columns};
use crate::components::menu::choice_menu;
use crate::components::status::{Placeholder, Status, error_banner, full_status};
use crate::components::tabs::scrolling_tabs;
use crate::config::LibraryGrouping;
use crate::design::{gap, page, size};
use crate::freshness::Freshness;
use crate::jellyfin::{
    Api, Item, Kind, Library, Sort, UserDataChange, apply_user_data, apply_user_data_shared,
};
use crate::nav::Nav;

/// Decoded posters kept per grid: a few full screens' worth (each ~0.6 MB), so
/// scrolling back is instant while memory stays bounded.
const POSTERS_KEPT: usize = 200;

pub struct SortChanged(pub Sort);

/// Movies or Series page: every item of one kind from all Libraries, or, with
/// `Separate` grouping, from the one Library picked in its tabs.
pub struct LibraryView {
    kind: Kind,
    api: Api,
    /// The order `items` are in, and the saved preference.
    sort: Sort,
    /// A picked order not loaded yet; saved only once it is. Stays after a failure, so
    /// Retry asks for it again.
    requested: Option<Sort>,
    grouping: LibraryGrouping,
    /// This kind's Libraries, in server order; loaded only with `Separate` grouping.
    libraries: Vec<Library>,
    /// The Library tab highlighted; `None` is All.
    picked: Option<Library>,
    /// The Library `items` came from; a failed load puts `picked` back to it.
    shown: Option<Library>,
    /// Shared with their cards, which would otherwise copy each one per frame.
    items: Vec<Rc<Item>>,
    images: Entity<LruImages>,
    /// `items` names lowercased once per load, for Search's per-keystroke matching.
    names: Vec<String>,
    loading: bool,
    pending_user_data: Vec<UserDataChange>,
    error: Option<SharedString>,
    scroll: UniformListScrollHandle,
    /// The keyboard's place in the grid.
    cursor: Cursor,
    columns: usize,
    card_width: Pixels,
    freshness: Freshness,
    _load: Task<()>,
}

impl EventEmitter<SortChanged> for LibraryView {}
impl EventEmitter<Nav> for LibraryView {}

impl LibraryView {
    pub fn new(
        kind: Kind,
        api: Api,
        sort: Sort,
        grouping: LibraryGrouping,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            kind,
            api,
            sort,
            requested: None,
            grouping,
            libraries: Vec::new(),
            picked: None,
            shown: None,
            items: Vec::new(),
            images: cx.new(|cx| LruImages::new(POSTERS_KEPT, cx)),
            names: Vec::new(),
            loading: false,
            pending_user_data: Vec::new(),
            error: None,
            scroll: UniformListScrollHandle::new(),
            cursor: Cursor::new(cx),
            columns: 1,
            card_width: size::poster_min_w(),
            freshness: Freshness::default(),
            _load: Task::ready(()),
        }
    }

    /// Loaded items whose name contains `needle` (already lowercase); empty until the
    /// tab is first opened.
    pub fn name_matches(&self, needle: &str) -> impl Iterator<Item = &Rc<Item>> {
        self.items
            .iter()
            .zip(&self.names)
            .filter(move |(_, name)| name.contains(needle))
            .map(|(item, _)| item)
    }

    /// Marks the data out of date, so the next tab visit reloads it.
    pub fn mark_stale(&mut self) {
        self.freshness.mark_stale();
        // a load already in flight may predate the change; drop it so it can't mark itself fresh
        self._load = Task::ready(());
        self.loading = false;
        self.pending_user_data.clear();
    }

    /// Episode or Season changes can flip a Series' watched badge without naming the Series.
    pub fn apply_user_data(
        &mut self,
        changes: &[UserDataChange],
        visible: bool,
        cx: &mut Context<Self>,
    ) {
        if apply_user_data_shared(&mut self.items, changes) {
            cx.notify();
        }
        if self.kind == Kind::Series
            && (self.freshness.is_loaded() || self.loading)
            && names_unknown(&self.items, changes)
        {
            self.mark_stale();
            if visible {
                self.refresh(cx);
            }
        } else if self.loading {
            self.pending_user_data.extend_from_slice(changes);
        }
    }

    pub fn refresh_if_stale(&mut self, cx: &mut Context<Self>) {
        if !self.loading && self.freshness.needs_reload(cx) {
            self.refresh(cx);
        }
    }

    /// Merged drops the picked Library; either way the next visit reloads.
    pub fn set_grouping(&mut self, grouping: LibraryGrouping, cx: &mut Context<Self>) {
        self.grouping = grouping;
        if grouping == LibraryGrouping::Merged {
            self.libraries.clear();
            self.picked = None;
            self.shown = None;
        }
        self.mark_stale();
        cx.notify();
    }

    fn pick(&mut self, library: Option<Library>, cx: &mut Context<Self>) {
        if library == self.picked {
            return;
        }
        self.picked = library;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
        self.refresh(cx);
    }

    /// Keeps showing the current list until fresh data arrives.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let (api, kind) = (self.api.clone(), self.kind);
        let sort = self.requested.unwrap_or(self.sort);
        let separate = self.grouping == LibraryGrouping::Separate;
        let picked = self.picked.clone();
        let known = self.libraries.clone();
        self.pending_user_data.clear();
        self.loading = true;
        cx.notify();
        // replacing task cancels older in-flight load
        self._load = cx.spawn(async move |this, cx| {
            // whole-Library JSON is large; decode it off the UI thread
            let result = cx
                .background_spawn(async move {
                    let lookup = if separate {
                        api.libraries().await.map(|mut libraries| {
                            libraries.retain(|library| library.kind == kind);
                            libraries
                        })
                    } else {
                        Ok(Vec::new())
                    };
                    let (libraries, picked, lookup_error) = after_lookup(lookup, known, picked);
                    let items = api.library(kind, sort, picked.as_ref()).await?;
                    let names = items.iter().map(|item| item.name.to_lowercase()).collect();
                    anyhow::Ok((libraries, picked, items, names, lookup_error))
                })
                .await;
            this.update(cx, |this, cx| {
                this.loading = false;
                let pending = std::mem::take(&mut this.pending_user_data);
                match result {
                    Ok((libraries, picked, mut items, names, lookup_error)) => {
                        apply_user_data(&mut items, &pending);
                        if picked != this.picked || sort != this.sort {
                            this.scroll.scroll_to_item(0, ScrollStrategy::Top);
                        }
                        this.libraries = libraries;
                        this.picked = picked.clone();
                        this.shown = picked;
                        this.items = items.into_iter().map(Rc::new).collect();
                        this.names = names;
                        this.requested = None;
                        if sort != this.sort {
                            this.sort = sort;
                            cx.emit(SortChanged(sort));
                        }
                        // a failed lookup leaves the view stale, so the next visit asks again
                        if lookup_error.is_none() {
                            this.freshness.mark_loaded();
                        } else {
                            this.freshness.mark_stale();
                        }
                        this.error = lookup_error
                            .map(|err| format!("Could not load Libraries: {err}").into());
                    }
                    Err(err) => {
                        this.picked = this.shown.clone();
                        this.error = Some(format!("Could not load {}: {err}", this.title()).into())
                    }
                }
                cx.notify();
            })
            .ok();
        });
    }

    fn set_sort(&mut self, sort: Sort, cx: &mut Context<Self>) {
        let requested = (sort != self.sort).then_some(sort);
        // nothing pending to drop, or already on its way
        if requested == self.requested && (requested.is_none() || self.loading) {
            return;
        }
        self.requested = requested;
        self.refresh(cx);
    }

    fn cursor_index(&self) -> Option<usize> {
        self.cursor.index(self.items.iter().map(|i| i.id.as_str()))
    }

    fn key(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(ix) = self.cursor_index() else {
            return;
        };
        match key {
            Key::Move(to) => {
                if let Some(next) = step(ix, self.items.len(), self.columns, to) {
                    self.cursor.set(&self.items[next].id, next);
                    cx.notify();
                }
            }
            Key::Open => cx.emit(Nav::Open(Item::clone(&self.items[ix]))),
            Key::Play => cx.emit(Nav::Play(Item::clone(&self.items[ix]))),
        }
    }

    fn render_rows(
        &self,
        rows: Range<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let focused = self.cursor_index().filter(|_| self.cursor.shown(window));
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let start = row * self.columns;
            let end = (start + self.columns).min(self.items.len());
            let mut cards = Vec::with_capacity(end - start);
            for ix in start..end {
                cards.push(self.render_card(ix, focused == Some(ix), window, cx));
            }
            out.push(grid_row(cards).into_any_element());
        }
        out
    }

    fn title(&self) -> &'static str {
        match self.kind {
            Kind::Series => "Series",
            // this view only ever holds Movie or Series; Episode/Other can't reach here
            Kind::Movie | Kind::Episode | Kind::Other => "Movies",
        }
    }

    fn render_card(
        &self,
        ix: usize,
        focused: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let item = &self.items[ix];
        // a click moves the keyboard here too, so it is here again after Back
        let item_ = Rc::clone(item);
        let open: OnClick = Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.cursor.set(&item_.id, ix);
            cx.emit(Nav::Open(Item::clone(&item_)))
        }));
        let item_ = Rc::clone(item);
        let play: OnClick = Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            this.cursor.set(&item_.id, ix);
            cx.emit(Nav::Play(Item::clone(&item_)))
        }));
        let slot = CardSlot {
            width: self.card_width,
            focused,
        };
        poster_card(&self.api, item, slot, play, open, window, cx)
    }

    /// All, then one tab per Library; none unless there are two or more to pick from.
    fn render_library_tabs(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        if self.libraries.len() < 2 {
            return None;
        }
        let selected = self.picked.as_ref().map_or(0, |picked| {
            self.libraries
                .iter()
                .position(|library| library == picked)
                .map_or(0, |ix| ix + 1)
        });
        let labels = std::iter::once(SharedString::from("All"))
            .chain(self.libraries.iter().map(|l| l.name.clone().into()));
        let tabs = scrolling_tabs(
            "library-tabs",
            labels,
            selected,
            cx.listener(|this, ix: &usize, _, cx| {
                let library = ix.checked_sub(1).and_then(|ix| this.libraries.get(ix));
                this.pick(library.cloned(), cx)
            }),
        );
        Some(div().px(page()).pb(gap::item()).child(tabs))
    }

    fn render_sort_menu(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity().downgrade();
        let pending = self.requested.filter(|_| self.loading);
        let current = pending.unwrap_or(self.sort);
        let label = match pending {
            Some(sort) => format!("Sorting by {}…", sort.label()),
            None => format!("Sort: {}", self.sort.label()),
        };
        choice_menu(
            menu_button("library-sort", cx).label(label),
            Sort::ALL
                .iter()
                .map(|sort| (sort.label().into(), *sort == current))
                .collect(),
            false,
            move |ix, cx| {
                this.update(cx, |this, cx| this.set_sort(Sort::ALL[ix], cx))
                    .ok();
            },
            |_, _, _| {},
        )
    }
}

/// The tabs, the picked Library, and why the lookup failed, if it did. A failed lookup
/// keeps what was confirmed last; only a successful one can drop the pick.
fn after_lookup(
    lookup: anyhow::Result<Vec<Library>>,
    known: Vec<Library>,
    picked: Option<Library>,
) -> (Vec<Library>, Option<Library>, Option<anyhow::Error>) {
    match lookup {
        Ok(libraries) => {
            // a picked Library that's gone (or the only one left) falls back to All
            let picked = picked.filter(|p| libraries.len() > 1 && libraries.contains(p));
            (libraries, picked, None)
        }
        Err(err) => (known, picked, Some(err)),
    }
}

fn names_unknown(items: &[impl Borrow<Item>], changes: &[UserDataChange]) -> bool {
    changes
        .iter()
        .any(|change| !items.iter().any(|item| item.borrow().id == change.item_id))
}

impl Render for LibraryView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (columns, card_width) = poster_columns(window);
        if columns != self.columns {
            self.cursor.reveal_next();
        }
        (self.columns, self.card_width) = (columns, card_width);
        if self.cursor.take_reveal(window)
            && let Some(ix) = self.cursor_index()
        {
            self.scroll
                .scroll_to_item(ix / self.columns, ScrollStrategy::Nearest);
        }

        let count = (!self.items.is_empty()).then_some(self.items.len());
        let header = header_row(
            counted_title(self.title(), count, cx),
            self.render_sort_menu(cx),
        )
        .px(page())
        .py(gap::group());

        let body = if self.items.is_empty()
            && let Some(status) = Status::pick(
                self.error.clone(),
                self.loading,
                Some(format!("No {}", self.title().to_lowercase()).into()),
            ) {
            let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.refresh(cx)));
            grow()
                .child(full_status(
                    status,
                    Placeholder::Grid,
                    retry,
                    self.loading,
                    cx,
                ))
                .into_any_element()
        } else {
            let rows = self.items.len().div_ceil(self.columns);
            // the view owns the cache, so returning to this tab shows posters at once
            image_cache(lru_images(&self.images))
                .flex_1()
                .min_h_0()
                .child(
                    browse::group("library-browse", &self.cursor, {
                        let this = cx.entity().downgrade();
                        move |key, _, cx| {
                            this.update(cx, |this, cx| this.key(key, cx)).ok();
                        }
                    })
                    .size_full()
                    .child(
                        uniform_list(
                            "library-grid",
                            rows,
                            cx.processor(|this, range, window, cx| {
                                this.render_rows(range, window, cx)
                            }),
                        )
                        .size_full()
                        .track_scroll(&self.scroll),
                    ),
                )
                .into_any_element()
        };

        let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let banner = self
            .error
            .clone()
            .filter(|_| !self.items.is_empty())
            .map(|error| {
                error_banner(error, retry, self.loading, cx)
                    .px(page())
                    .pb(gap::item())
            });

        v_flex()
            .size_full()
            .child(header)
            .children(self.render_library_tabs(cx))
            .children(banner)
            .child(body)
    }
}

#[cfg(test)]
mod tests {
    use super::after_lookup;
    use crate::jellyfin::{Kind, Library};

    fn library(id: &str) -> Library {
        Library {
            id: id.into(),
            name: id.into(),
            kind: Kind::Movie,
        }
    }

    #[test]
    fn only_a_successful_lookup_can_drop_the_picked_library() {
        let both = vec![library("a"), library("b")];
        let picked = Some(library("b"));

        let (tabs, kept, error) = after_lookup(
            Err(anyhow::anyhow!("offline")),
            both.clone(),
            picked.clone(),
        );
        assert!(tabs == both && kept == picked && error.is_some());

        let (_, kept, error) = after_lookup(Ok(both.clone()), Vec::new(), picked.clone());
        assert!(kept == picked && error.is_none());

        // gone, or the only one left: back to All
        let others = vec![library("a"), library("c")];
        assert!(
            after_lookup(Ok(others), both.clone(), picked.clone())
                .1
                .is_none()
        );
        assert!(
            after_lookup(Ok(vec![library("b")]), both, picked)
                .1
                .is_none()
        );
    }

    use super::{Item, UserDataChange, names_unknown};

    #[test]
    fn unknown_changes_are_detected() {
        let mut items = [Item::default(), Item::default()];
        items[0].id = "a".into();
        items[1].id = "b".into();
        let changes = ["a", "z"].map(|id| UserDataChange {
            item_id: id.into(),
            data: Default::default(),
        });
        assert!(!names_unknown(&items, &changes[..1]));
        assert!(names_unknown(&items, &changes));
        assert!(!names_unknown(&items, &[]));
    }
}
