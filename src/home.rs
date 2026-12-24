use futures::future::{BoxFuture, FutureExt as _};
use gpui_kit::component::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::future::Future;
use std::time::{Duration, Instant};

use crate::components::browse::{self, Cursor, Key, Move, reveal_child, step};
use crate::components::button::{GhostState as _, VegaSize as _, icon_button};
use crate::components::hero::HeroPlaceholder;
use crate::components::image_cache::{LruImages, lru_images};
use crate::components::layout::{rows_page, scroll_row};
use crate::components::row::{failed_row, paged_row};
use crate::components::status::{Placeholder, Status, error_banner, full_status};
use crate::components::{OnClick, card, typography};
use crate::config::{HideSpoilers, HomeLayout};
use crate::design::{page, size};
use crate::freshness::Freshness;
use crate::jellyfin::{Api, Item, Kind, Library, UserDataChange, apply_user_data, blurred};
use crate::nav::Nav;

mod hero;

use hero::{Carousel, HERO_SLIDES};

const PER_ROW: usize = 24;
// four rows of up to 24 cards, with room to scroll back
const IMAGES_KEPT: usize = 120;
const PAGE_ANIMATION: Duration = Duration::from_millis(350);
/// One independently loaded part of Home. It keeps its data while reloading and after
/// a failed reload.
#[derive(Default)]
struct Section<T> {
    data: T,
    loading: bool,
    error: Option<SharedString>,
    /// The request in flight; replacing or dropping it means an old answer can't land.
    load: Option<Task<()>>,
}

impl<T> Section<T> {
    fn start(&mut self, load: Task<()>) {
        self.loading = true;
        self.load = Some(load);
    }

    fn cancel(&mut self) {
        self.loading = false;
        self.load = None;
    }

    fn finish(&mut self, result: Result<T, SharedString>) {
        self.loading = false;
        match result {
            Ok(data) => {
                self.data = data;
                self.error = None;
            }
            Err(err) => self.error = Some(err),
        }
    }

    fn state(&self) -> (bool, Option<&SharedString>) {
        (self.loading, self.error.as_ref())
    }
}

#[derive(Clone)]
enum Slot {
    ContinueWatching,
    NextUp,
    Movies,
    Series,
    /// Modern layout: which Libraries there are.
    Libraries,
    /// Modern layout: one Library's newest items.
    Library(String),
}

/// Why a row has no fresh data, and what Retry asks for again.
struct Failure {
    slots: Vec<Slot>,
    message: SharedString,
    retrying: bool,
}

impl Failure {
    fn of(slot: Slot, (retrying, error): (bool, Option<&SharedString>)) -> Option<Self> {
        Some(Self {
            slots: vec![slot],
            message: format!("Could not load: {}", error?).into(),
            retrying,
        })
    }
}

struct RowView {
    title: SharedString,
    id: SharedString,
    failure: Option<Failure>,
}

/// A row's scroll position and keyboard place, kept by row id while rows come and go.
struct RowState {
    id: SharedString,
    /// Drives the heading arrows.
    scroll: ScrollHandle,
    cursor: Cursor,
}

/// Continue Watching and Next Up: stills that play, captions that open.
fn is_wide(row: &str) -> bool {
    matches!(row, "row-continue" | "row-next-up")
}

/// Simple: Continue Watching, Next Up, Movies row, Series row, all Libraries merged.
/// Modern: hero carousel of the newest unwatched films and Series, Continue Watching, Next Up,
/// then one row per Library.
pub struct HomeView {
    api: Api,
    layout: HomeLayout,
    continue_watching: Section<Vec<Item>>,
    next_up: Section<Vec<Item>>,
    /// Simple's Movies and Series rows; Modern's hero picks from the same.
    movies: Section<Vec<Item>>,
    series: Section<Vec<Item>>,
    /// Modern only: the lookup of which Libraries there are.
    libraries: Section<()>,
    /// Modern only: each Library's row, in server order.
    library_rows: Vec<(Library, Section<Vec<Item>>)>,
    /// Modern only: the hero's slides, replaced by full details as those arrive.
    featured: Vec<Item>,
    /// Per row, same order as `render`'s rows.
    rows: Vec<RowState>,
    /// The page's own scroll, to bring the keyboard's row into view.
    page_scroll: ScrollHandle,
    /// Arrow-driven slide in progress; advanced each frame in `render`.
    paging: Option<Paging>,
    /// Loaded once every section has answered without an error.
    freshness: Freshness,
    /// Lives with the view so its images survive pages drawn on top.
    images: Entity<LruImages>,
    hero: Carousel,
    hero_focus: FocusHandle,
    hero_dots_focus: FocusHandle,
    /// Whether Home is the page on screen.
    shown: bool,
    _enrich: Task<()>,
    /// The one wait for the next hero slide; `None` while rotation is held.
    advance: Option<Task<()>>,
    /// Set on first render, the first time there is a window to watch.
    activation: Option<Subscription>,
}

struct Paging {
    row: usize,
    from: Pixels,
    to: Pixels,
    start: Instant,
}

impl EventEmitter<Nav> for HomeView {}

impl HomeView {
    pub fn new(api: Api, layout: HomeLayout, cx: &mut Context<Self>) -> Self {
        Self {
            api,
            layout,
            continue_watching: Section::default(),
            next_up: Section::default(),
            movies: Section::default(),
            series: Section::default(),
            libraries: Section::default(),
            library_rows: Vec::new(),
            featured: Vec::new(),
            rows: Vec::new(),
            page_scroll: ScrollHandle::new(),
            paging: None,
            freshness: Freshness::default(),
            images: cx.new(|cx| LruImages::new(IMAGES_KEPT, cx)),
            hero: Carousel::default(),
            hero_focus: cx.focus_handle(),
            hero_dots_focus: cx.focus_handle(),
            shown: false,
            _enrich: Task::ready(()),
            advance: None,
            activation: None,
        }
    }

    /// Told by the window which page is up; a hidden Home must not keep rotating.
    pub fn set_shown(&mut self, shown: bool) {
        self.shown = shown;
        if !shown {
            self.advance = None;
            // no hover-out arrives for a page that stopped being drawn
            self.hero.hovered = false;
        }
    }

    /// Marks the data out of date, so the next tab visit reloads it.
    pub fn mark_stale(&mut self) {
        self.freshness.mark_stale();
        // loads already in flight may predate the change
        self.continue_watching.cancel();
        self.next_up.cancel();
        self.movies.cancel();
        self.series.cancel();
        self.libraries.cancel();
        for (_, row) in &mut self.library_rows {
            row.cancel();
        }
        self._enrich = Task::ready(());
    }

    /// Switches layout; Modern's Library rows load on the next visit.
    pub fn set_layout(&mut self, layout: HomeLayout, cx: &mut Context<Self>) {
        self.layout = layout;
        self.mark_stale();
        cx.notify();
    }

    /// Reloads unless the data is under a minute old.
    pub fn refresh_if_stale(&mut self, cx: &mut Context<Self>) {
        let loading = self.states().any(|(loading, _)| loading);
        if !loading && self.freshness.needs_reload(cx) {
            self.refresh(cx);
        }
    }

    /// Patch existing cards; row membership is refreshed separately.
    pub fn apply_user_data(&mut self, changes: &[UserDataChange], cx: &mut Context<Self>) {
        let mut changed = false;
        for items in [
            &mut self.continue_watching.data,
            &mut self.next_up.data,
            &mut self.movies.data,
            &mut self.series.data,
            &mut self.featured,
        ]
        .into_iter()
        .chain(self.library_rows.iter_mut().map(|(_, row)| &mut row.data))
        {
            changed |= apply_user_data(items, changes);
        }
        if changed {
            cx.notify();
        }
    }

    /// Reloads every section on its own; each keeps its current data until then.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        for slot in [
            Slot::ContinueWatching,
            Slot::NextUp,
            Slot::Movies,
            Slot::Series,
        ] {
            self.load(slot, cx);
        }
        // each layout fetches only the rows it shows
        if self.layout == HomeLayout::Modern {
            self.load(Slot::Libraries, cx);
        }
    }

    fn load(&mut self, slot: Slot, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let modern = self.layout == HomeLayout::Modern;
        let request: BoxFuture<'static, anyhow::Result<Vec<Item>>> = match &slot {
            Slot::ContinueWatching => async move { api.resume(PER_ROW).await }.boxed(),
            // over-fetch here and below: what Continue Watching holds is left out
            Slot::NextUp => async move { api.next_up_all(PER_ROW * 2).await }.boxed(),
            Slot::Movies => {
                let limit = if modern { HERO_SLIDES * 2 } else { PER_ROW * 2 };
                async move { api.latest_unplayed(Kind::Movie, limit).await }.boxed()
            }
            Slot::Series => {
                let limit = if modern { HERO_SLIDES } else { PER_ROW };
                async move { api.latest_unplayed(Kind::Series, limit).await }.boxed()
            }
            Slot::Library(id) => {
                let Some((library, _)) = self.library_rows.iter().find(|(l, _)| l.id == *id) else {
                    return;
                };
                let library = library.clone();
                async move { api.latest_in(&library, PER_ROW).await }.boxed()
            }
            Slot::Libraries => {
                let load = fetch(
                    async move { api.libraries().await },
                    Self::libraries_loaded,
                    cx,
                );
                self.libraries.start(load);
                cx.notify();
                return;
            }
        };
        let loaded = slot.clone();
        let load = fetch(
            request,
            move |this, result, cx| this.items_loaded(loaded, result, cx),
            cx,
        );
        if let Some(section) = self.items_section(&slot) {
            section.start(load);
        }
        cx.notify();
    }

    /// Asks again for what failed, unless it is already being asked.
    fn retry(&mut self, slots: &[Slot], cx: &mut Context<Self>) {
        for slot in slots {
            let loading = match slot {
                Slot::Libraries => self.libraries.loading,
                _ => self.items_section(slot).is_some_and(|s| s.loading),
            };
            if !loading {
                self.load(slot.clone(), cx);
            }
        }
    }

    fn items_section(&mut self, slot: &Slot) -> Option<&mut Section<Vec<Item>>> {
        match slot {
            Slot::ContinueWatching => Some(&mut self.continue_watching),
            Slot::NextUp => Some(&mut self.next_up),
            Slot::Movies => Some(&mut self.movies),
            Slot::Series => Some(&mut self.series),
            Slot::Libraries => None,
            Slot::Library(id) => self
                .library_rows
                .iter_mut()
                .find(|(library, _)| library.id == *id)
                .map(|(_, section)| section),
        }
    }

    fn items_loaded(
        &mut self,
        slot: Slot,
        result: Result<Vec<Item>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(section) = self.items_section(&slot) else {
            return;
        };
        section.finish(result);
        if matches!(slot, Slot::Movies | Slot::Series)
            && self.layout == HomeLayout::Modern
            && !self.movies.loading
            && !self.series.loading
        {
            self.choose_featured(cx);
        }
        self.settle();
    }

    /// A successful lookup decides which Library rows exist; kept ones keep their items.
    fn libraries_loaded(
        &mut self,
        result: Result<Vec<Library>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let result = result.map(|libraries| {
            let mut old = std::mem::take(&mut self.library_rows);
            self.library_rows = libraries
                .into_iter()
                .map(|library| {
                    let kept = old.iter().position(|(o, _)| o.id == library.id);
                    let section = kept.map(|ix| old.remove(ix).1).unwrap_or_default();
                    (library, section)
                })
                .collect();
            let ids: Vec<_> = self
                .library_rows
                .iter()
                .map(|(l, _)| l.id.clone())
                .collect();
            for id in ids {
                self.load(Slot::Library(id), cx);
            }
        });
        self.libraries.finish(result);
        self.settle();
    }

    /// Loading and error of each section the current layout uses.
    fn states(&self) -> impl Iterator<Item = (bool, Option<&SharedString>)> {
        let modern = self.layout == HomeLayout::Modern;
        [
            self.continue_watching.state(),
            self.next_up.state(),
            self.movies.state(),
            self.series.state(),
        ]
        .into_iter()
        .chain(modern.then(|| self.libraries.state()))
        .chain(
            self.library_rows
                .iter()
                .filter(move |_| modern)
                .map(|(_, row)| row.state()),
        )
    }

    /// Fresh only once every section has answered without an error.
    fn settle(&mut self) {
        if self
            .states()
            .all(|(loading, error)| !loading && error.is_none())
        {
            self.freshness.mark_loaded();
        }
    }

    /// What row `id` shows, in order.
    fn row_items(&self, id: &str) -> Vec<&Item> {
        let resumed = &self.continue_watching.data;
        match id {
            "row-continue" => resumed.iter().collect(),
            "row-next-up" => not_resumed(&self.next_up.data, resumed)
                .take(PER_ROW)
                .collect(),
            "row-movies" => not_resumed(&self.movies.data, resumed)
                // unstarted only
                .filter(|i| i.user_data.playback_position_ticks == 0)
                .take(PER_ROW)
                .collect(),
            "row-series" => self.series.data.iter().take(PER_ROW).collect(),
            _ => self
                .library_rows
                .iter()
                .find(|(library, _)| id.strip_prefix("row-library-") == Some(&library.id))
                .map(|(_, section)| section.data.iter().collect())
                .unwrap_or_default(),
        }
    }

    /// Picks item `ix` of `row` for the keyboard, then plays or opens it.
    fn activate(&mut self, row: &str, id: &str, play: bool, cx: &mut Context<Self>) {
        let items = self.row_items(row);
        let Some((ix, item)) = items
            .iter()
            .enumerate()
            .find(|(_, item)| item.id == id)
            .map(|(ix, item)| (ix, (*item).clone()))
        else {
            return;
        };
        if let Some(state) = self.rows.iter_mut().find(|state| state.id == row) {
            state.cursor.set(&item.id, ix);
        }
        cx.emit(match play {
            true => Nav::Play(item),
            // an Episode's caption names its Series, so it opens that
            false if is_wide(row) => Nav::Open(item.detail_target()),
            false => Nav::Open(item),
        });
    }

    fn row_key(&mut self, row: &str, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row_ix) = self.rows.iter().position(|state| state.id == row) else {
            return;
        };
        let ids: Vec<String> = self.row_items(row).iter().map(|i| i.id.clone()).collect();
        let cursor = &self.rows[row_ix].cursor;
        let Some(ix) = cursor.index(ids.iter().map(String::as_str)) else {
            return;
        };
        match key {
            Key::Open => self.activate(row, &ids[ix], false, cx),
            Key::Play => self.activate(row, &ids[ix], true, cx),
            Key::Move(to @ (Move::Left | Move::Right)) => {
                if let Some(next) = step(ix, ids.len(), ids.len(), to) {
                    self.rows[row_ix].cursor.set(&ids[next], next);
                    cx.notify();
                }
            }
            Key::Move(to) => {
                let filled = |other: &usize| !self.row_items(&self.rows[*other].id).is_empty();
                let other = match to {
                    Move::Up => (0..row_ix).rev().find(filled),
                    _ => (row_ix + 1..self.rows.len()).find(filled),
                };
                if let Some(other) = other {
                    let cursor = &mut self.rows[other].cursor;
                    cursor.reveal_next();
                    cursor.focus_handle().focus(window, cx);
                    cx.notify();
                }
            }
        }
    }

    /// Row `id`'s cards, the keyboard's one marked.
    fn cards(
        &self,
        id: &SharedString,
        cursor: &Cursor,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let items = self.row_items(id);
        let focused = cursor
            .index(items.iter().map(|i| i.id.as_str()))
            .filter(|_| cursor.shown(window));
        let hide_spoilers = cx.global::<HideSpoilers>().0;
        items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let click = |play: bool, cx: &mut Context<Self>| -> OnClick {
                    let (row, item) = (id.clone(), SharedString::from(&item.id));
                    Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.activate(&row, &item, play, cx)
                    }))
                };
                let (on_play, on_open) = (click(true, cx), click(false, cx));
                let slot = |width| card::CardSlot {
                    width,
                    focused: focused == Some(ix),
                };
                if !is_wide(id) {
                    let slot = slot(size::poster_w());
                    return card::poster_card(&self.api, item, slot, on_play, on_open, window, cx);
                }
                // Continue Watching/Next Up stills give away unwatched Episodes
                let spoiler = hide_spoilers && item.kind == Kind::Episode && !item.user_data.played;
                let still = self
                    .api
                    .wide_image_url(item)
                    .map(|url| if spoiler { blurred(&url) } else { url });
                let slot = slot(size::wide_w());
                card::wide_card(item, still, slot, on_play, on_open, window, cx)
            })
            .collect()
    }

    /// Slides row `row` about one viewport forward (`next`) or back, snapping so a card
    /// starts at the left gutter: forward brings the first cropped card there.
    fn page(&mut self, row: usize, next: bool, window: &mut Window) {
        let gutter = page();
        let scroll = &self.rows[row].scroll;
        let viewport = scroll.bounds();
        // card lefts/rights in content coords (child bounds are unscrolled)
        let cards: Vec<(Pixels, Pixels)> = (0..)
            .map_while(|ix| scroll.bounds_for_item(ix))
            .map(|b| (b.left() - viewport.left(), b.right() - viewport.left()))
            .collect();
        let from = scroll.offset().x;
        // content x at viewport's left edge; offset.x runs 0 (start) down to -max (end)
        let view = -from;
        let slack = px(1.);
        let target = if next {
            cards
                .iter()
                .find(|(_, right)| *right > view + viewport.size.width - gutter + slack)
                .map_or(scroll.max_offset().x, |(left, _)| *left - gutter)
        } else {
            let first = cards
                .iter()
                .find(|(left, _)| *left >= view + gutter - slack)
                .map_or(px(0.), |(left, _)| *left);
            let earliest = first - (viewport.size.width - gutter * 2.);
            cards
                .iter()
                .find(|(left, _)| *left >= earliest - slack)
                .map_or(px(0.), |(left, _)| *left - gutter)
        };
        let to = -target.clamp(px(0.), scroll.max_offset().x);
        self.paging = Some(Paging {
            row,
            from,
            to,
            start: Instant::now(),
        });
        window.refresh();
    }

    fn page_button(
        id: String,
        icon: IconName,
        row: usize,
        next: bool,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let tooltip = if next { "Next" } else { "Previous" };
        icon_button(ElementId::Name(id.into()), icon, tooltip, cx)
            .icon_xs()
            .ghost_disabled(disabled, cx)
            .on_click(cx.listener(move |this, _, window, _| this.page(row, next, window)))
    }

    /// Moves the sliding row one frame along; requests the next frame until done.
    fn advance_paging(&mut self, rows: &[RowState], window: &mut Window, cx: &App) {
        let Some(paging) = &self.paging else {
            return;
        };
        let t = if cx.reduce_motion() {
            1.
        } else {
            (paging.start.elapsed().as_secs_f32() / PAGE_ANIMATION.as_secs_f32()).min(1.)
        };
        let scroll = &rows[paging.row].scroll;
        let mut offset = scroll.offset();
        offset.x = paging.from + (paging.to - paging.from) * ease_out_quint()(t);
        scroll.set_offset(offset);
        if t < 1. {
            window.request_animation_frame();
        } else {
            self.paging = None;
        }
    }

    /// One Home row: its cards plus page arrows wired to this row's paging, or only
    /// why there are none.
    fn row(
        view: RowView,
        row: usize,
        state: &RowState,
        cards: Vec<AnyElement>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let RowView { title, id, failure } = view;
        let scroll = state.scroll.clone();
        let notice = failure.map(|failure| {
            let slots = failure.slots;
            let retry = cx.listener(move |this, _: &ClickEvent, _, cx| this.retry(&slots, cx));
            // the id keeps each row's Retry button distinct
            div()
                .id(SharedString::from(format!("{id}-error")))
                .child(error_banner(
                    failure.message,
                    Box::new(retry),
                    failure.retrying,
                    cx,
                ))
                .into_any_element()
        });
        if cards.is_empty() {
            return notice.map(|n| failed_row(typography::title(title), n).into_any_element());
        }
        let (offset, max) = (scroll.offset().x, scroll.max_offset().x);
        // max is 0 until first layout; keep right arrow live then (click is a clamped no-op)
        let at_end = max > px(0.) && offset <= -max;
        let previous = Self::page_button(
            format!("{id}-prev"),
            IconName::ChevronLeft,
            row,
            false,
            offset >= px(0.),
            cx,
        );
        let next = Self::page_button(
            format!("{id}-next"),
            IconName::ChevronRight,
            row,
            true,
            at_end,
            cx,
        );
        let group = browse::group(SharedString::from(format!("{id}-browse")), &state.cursor, {
            let (this, row) = (cx.entity().downgrade(), id.clone());
            move |key, window, cx| {
                this.update(cx, |this, cx| this.row_key(&row, key, window, cx))
                    .ok();
            }
        });
        let strip = group.child(scroll_row(id, &scroll, cards));
        Some(
            paged_row(
                typography::title(title),
                notice,
                strip,
                previous.into_any_element(),
                next.into_any_element(),
            )
            .into_any_element(),
        )
    }
}

impl Render for HomeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_rotation(window, cx);
        let modern = self.layout == HomeLayout::Modern;
        let row = |title: &str, id: &str, failure| RowView {
            title: title.to_string().into(),
            id: id.to_string().into(),
            failure,
        };
        // in screen order; each row's index is its state
        let mut rows = vec![
            row(
                "Continue Watching",
                "row-continue",
                Failure::of(Slot::ContinueWatching, self.continue_watching.state()),
            ),
            row(
                "Next Up",
                "row-next-up",
                Failure::of(Slot::NextUp, self.next_up.state()),
            ),
        ];
        let hero = if modern { self.hero_carousel(cx) } else { None };
        let pool_loading = self.movies.loading || self.series.loading;
        if modern {
            // the hero's two lists have no row of their own here
            let failed: Vec<_> = [(Slot::Movies, &self.movies), (Slot::Series, &self.series)]
                .into_iter()
                .filter_map(|(slot, section)| Some((slot, section.error.clone()?)))
                .collect();
            if let Some((_, error)) = failed.first() {
                let failure = Failure {
                    message: format!("Could not load: {error}").into(),
                    slots: failed.into_iter().map(|(slot, _)| slot).collect(),
                    retrying: pool_loading,
                };
                rows.insert(0, row("Featured", "row-featured", Some(failure)));
            }
            rows.push(row(
                "Libraries",
                "row-libraries",
                Failure::of(Slot::Libraries, self.libraries.state()),
            ));
            for (library, section) in &self.library_rows {
                rows.push(row(
                    &library.name,
                    &format!("row-library-{}", library.id),
                    Failure::of(Slot::Library(library.id.clone()), section.state()),
                ));
            }
        } else {
            rows.push(row(
                "Movies",
                "row-movies",
                Failure::of(Slot::Movies, self.movies.state()),
            ));
            rows.push(row(
                "Series",
                "row-series",
                Failure::of(Slot::Series, self.series.state()),
            ));
        }

        if hero.is_none() && rows.iter().all(|row| self.row_items(&row.id).is_empty()) {
            let loading = self.states().any(|(loading, _)| loading);
            let error: Option<SharedString> = self
                .states()
                .find_map(|(_, error)| error)
                .map(|error| format!("Could not load Home: {error}").into());
            // with a failure known and more still coming, the rows below say which
            if !(loading && error.is_some())
                && let Some(status) = Status::pick(
                    error,
                    loading,
                    Some("No movies or series on this server yet".into()),
                )
            {
                let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.refresh(cx)));
                return full_status(status, Placeholder::Rows, retry, loading, cx);
            }
        }

        let mut states = std::mem::take(&mut self.rows);
        if !states
            .iter()
            .map(|state| &state.id)
            .eq(rows.iter().map(|row| &row.id))
        {
            // a running slide targets a row by index, which may now be another row
            self.paging = None;
            let mut old = states;
            states = rows
                .iter()
                .map(|row| {
                    let kept = old.iter().position(|o| o.id == row.id);
                    kept.map(|ix| old.remove(ix)).unwrap_or_else(|| RowState {
                        id: row.id.clone(),
                        scroll: ScrollHandle::new(),
                        cursor: Cursor::new(cx),
                    })
                })
                .collect();
        }
        self.advance_paging(&states, window, cx);
        let placeholder = (modern && hero.is_none() && pool_loading).then_some(HeroPlaceholder);
        // the rows' place among the page's children, after what sits above them
        let mut child = usize::from(placeholder.is_some()) + usize::from(hero.is_some());
        let mut drawn = Vec::with_capacity(rows.len());
        for (ix, (row, state)) in rows.into_iter().zip(&mut states).enumerate() {
            if state.cursor.take_reveal(window) {
                let items = self.row_items(&row.id);
                if let Some(at) = state.cursor.index(items.iter().map(|i| i.id.as_str())) {
                    // the keyboard wins over a slide in progress
                    self.paging.take_if(|paging| paging.row == ix);
                    reveal_child(&state.scroll, at, Axis::Horizontal, page());
                    reveal_child(&self.page_scroll, child, Axis::Vertical, page());
                }
            }
            let cards = self.cards(&row.id, &state.cursor, window, cx);
            if let Some(element) = Self::row(row, ix, state, cards, cx) {
                drawn.push(element);
                child += 1;
            }
        }
        self.rows = states;
        // the view owns the cache, so returning to Home shows images at once
        image_cache(lru_images(&self.images))
            .size_full()
            .child(
                rows_page("home")
                    .track_scroll(&self.page_scroll)
                    .children(placeholder)
                    .children(hero)
                    .children(drawn),
            )
            .into_any_element()
    }
}

/// Runs `request` off the UI thread and hands its answer to `apply`.
fn fetch<T: Send + 'static>(
    request: impl Future<Output = anyhow::Result<T>> + Send + 'static,
    apply: impl FnOnce(&mut HomeView, Result<T, SharedString>, &mut Context<HomeView>) + 'static,
    cx: &mut Context<HomeView>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let result = cx.background_spawn(request).await;
        let result = result.map_err(|err| SharedString::from(err.to_string()));
        this.update(cx, |this, cx| {
            apply(this, result, cx);
            cx.notify();
        })
        .ok();
    })
}

/// `items` without those Continue Watching already shows. Applied when drawing, so it
/// holds whichever row answered first.
fn not_resumed<'a>(items: &'a [Item], resumed: &'a [Item]) -> impl Iterator<Item = &'a Item> {
    items
        .iter()
        .filter(|item| !resumed.iter().any(|r| r.id == item.id))
}

#[cfg(test)]
mod tests {
    use super::{Section, not_resumed};
    use crate::jellyfin::Item;

    fn item(id: &str, position: u64) -> Item {
        serde_json::from_value(serde_json::json!({
            "Id": id, "Name": id,
            "UserData": {"PlaybackPositionTicks": position},
        }))
        .unwrap()
    }

    fn ids<'a>(items: impl IntoIterator<Item = &'a Item>) -> Vec<&'a str> {
        items.into_iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn a_failed_reload_keeps_the_data_and_the_next_success_clears_the_error() {
        let mut section = Section::<Vec<u8>>::default();
        section.finish(Ok(vec![1]));
        section.finish(Err("offline".into()));
        assert_eq!(section.data, [1]);
        assert_eq!(section.error.as_deref(), Some("offline"));
        // an empty success is an answer, not a failure
        section.finish(Ok(Vec::new()));
        assert!(section.data.is_empty() && section.error.is_none());
    }

    #[test]
    fn rows_leave_out_what_continue_watching_shows_in_server_order() {
        let next_up = [item("a", 0), item("b", 0), item("c", 0)];
        let resumed = [item("b", 5)];
        assert_eq!(ids(not_resumed(&next_up, &resumed)), ["a", "c"]);
        assert_eq!(ids(not_resumed(&next_up, &[])), ["a", "b", "c"]);
    }
}
