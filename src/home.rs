use futures::future::{BoxFuture, FutureExt as _};
use gpui_kit::component::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::*;
use std::future::Future;
use std::time::{Duration, Instant};

use crate::components::browse::{self, Cursor, Key, Move, reveal_child, step};
use crate::components::button::{GhostState as _, VegaSize as _, icon_button};
use crate::components::hero::HeroPlaceholder;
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
#[cfg(test)]
mod tests;

use hero::{Carousel, HERO_SLIDES};

const PER_ROW: usize = 24;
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

/// What one part of Home loads, and which part of the screen it is.
#[derive(Clone)]
enum Slot {
    ContinueWatching,
    NextUp,
    Movies,
    Series,
    /// Modern layout: which Libraries there are. Its row never has cards.
    Libraries,
    /// Modern layout: one Library's newest items.
    Library(Library),
}

impl Slot {
    /// The row's element id, and what tells rows apart.
    fn id(&self) -> SharedString {
        match self {
            Self::ContinueWatching => "row-continue".into(),
            Self::NextUp => "row-next-up".into(),
            Self::Movies => "row-movies".into(),
            Self::Series => "row-series".into(),
            Self::Libraries => "row-libraries".into(),
            Self::Library(library) => format!("row-library-{}", library.id).into(),
        }
    }

    fn title(&self) -> SharedString {
        match self {
            Self::ContinueWatching => "Continue Watching".into(),
            Self::NextUp => "Next Up".into(),
            Self::Movies => "Movies".into(),
            Self::Series => "Series".into(),
            Self::Libraries => "Libraries".into(),
            Self::Library(library) => library.name.clone().into(),
        }
    }

    /// Continue Watching and Next Up: stills that play, captions that open.
    fn is_wide(&self) -> bool {
        matches!(self, Self::ContinueWatching | Self::NextUp)
    }
}

/// One part of Home: what it loaded, and the scroll and keyboard place of its row.
struct Row {
    slot: Slot,
    id: SharedString,
    section: Section<Vec<Item>>,
    /// Drives the heading arrows.
    scroll: ScrollHandle,
    cursor: Cursor,
}

impl Row {
    fn new(slot: Slot, cx: &App) -> Self {
        Self {
            id: slot.id(),
            slot,
            section: Section::default(),
            scroll: ScrollHandle::new(),
            cursor: Cursor::new(cx),
        }
    }
}

/// Simple: Continue Watching, Next Up, Movies row, Series row, all Libraries merged.
/// Modern: hero carousel of the newest unwatched films and Series, Continue Watching, Next Up,
/// then one row per Library.
pub struct HomeView {
    api: Api,
    layout: HomeLayout,
    /// Every part either layout uses, in screen order: the four fixed ones, the lookup of
    /// Libraries, then one per Library.
    rows: Vec<Row>,
    /// Modern only: the hero's slides, replaced by full details as those arrive.
    featured: Vec<Item>,
    /// The page's own scroll, to bring the keyboard's row into view.
    page_scroll: ScrollHandle,
    /// Arrow-driven slide in progress; advanced each frame in `render`.
    paging: Option<Paging>,
    /// Loaded once every section has answered without an error.
    freshness: Freshness,
    hero: Carousel,
    hero_focus: FocusHandle,
    hero_dots_focus: FocusHandle,
    hero_play_focus: FocusHandle,
    /// Whether Home is the page on screen.
    shown: bool,
    _enrich: Task<()>,
    /// The one wait for the next hero slide; `None` while rotation is held.
    advance: Option<Task<()>>,
    /// Set on first render, the first time there is a window to watch.
    activation: Option<Subscription>,
}

struct Paging {
    /// The id of the row sliding, and its scroll.
    row: SharedString,
    scroll: ScrollHandle,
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
            rows: [
                Slot::ContinueWatching,
                Slot::NextUp,
                Slot::Movies,
                Slot::Series,
                Slot::Libraries,
            ]
            .map(|slot| Row::new(slot, cx))
            .into(),
            featured: Vec::new(),
            page_scroll: ScrollHandle::new(),
            paging: None,
            freshness: Freshness::default(),
            hero: Carousel::default(),
            hero_focus: cx.focus_handle(),
            hero_dots_focus: cx.focus_handle(),
            hero_play_focus: cx.focus_handle(),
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
        for row in &mut self.rows {
            row.section.cancel();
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
        let rows = self.rows.iter_mut().map(|row| &mut row.section.data);
        for items in rows.chain([&mut self.featured]) {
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
            Slot::Libraries => {
                let load = fetch(
                    async move { api.libraries().await },
                    Self::libraries_loaded,
                    cx,
                );
                return self.start(&slot, load, cx);
            }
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
            Slot::Library(library) => {
                let library = library.clone();
                async move { api.latest_in(&library, PER_ROW).await }.boxed()
            }
        };
        let loaded = slot.clone();
        let load = fetch(
            request,
            move |this, result, cx| this.items_loaded(loaded, result, cx),
            cx,
        );
        self.start(&slot, load, cx);
    }

    fn start(&mut self, slot: &Slot, load: Task<()>, cx: &mut Context<Self>) {
        if let Some(row) = self.row_mut(&slot.id()) {
            row.section.start(load);
        }
        cx.notify();
    }

    /// Asks again for what failed, unless it is already being asked.
    fn retry(&mut self, slots: &[Slot], cx: &mut Context<Self>) {
        for slot in slots {
            if self.row(&slot.id()).is_some_and(|r| !r.section.loading) {
                self.load(slot.clone(), cx);
            }
        }
    }

    fn position(&self, id: &str) -> Option<usize> {
        self.rows.iter().position(|row| row.id == id)
    }

    fn row(&self, id: &str) -> Option<&Row> {
        self.rows.iter().find(|row| row.id == id)
    }

    fn row_mut(&mut self, id: &str) -> Option<&mut Row> {
        self.rows.iter_mut().find(|row| row.id == id)
    }

    /// What `slot` last loaded, as the server answered.
    fn loaded(&self, slot: &Slot) -> &[Item] {
        self.row(&slot.id())
            .map_or(&[], |row| row.section.data.as_slice())
    }

    fn is_loading(&self, slot: &Slot) -> bool {
        self.row(&slot.id()).is_some_and(|row| row.section.loading)
    }

    /// Whether the current layout loads `slot`.
    fn uses(&self, slot: &Slot) -> bool {
        self.layout == HomeLayout::Modern || !matches!(slot, Slot::Libraries | Slot::Library(_))
    }

    /// Whether it draws a row for `slot`: Modern's Movies and Series only feed the hero.
    fn draws(&self, slot: &Slot) -> bool {
        let feeds_hero =
            self.layout == HomeLayout::Modern && matches!(slot, Slot::Movies | Slot::Series);
        self.uses(slot) && !feeds_hero
    }

    fn items_loaded(
        &mut self,
        slot: Slot,
        result: Result<Vec<Item>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let Some(row) = self.row_mut(&slot.id()) else {
            return;
        };
        row.section.finish(result);
        if matches!(slot, Slot::Movies | Slot::Series)
            && self.layout == HomeLayout::Modern
            && !self.is_loading(&Slot::Movies)
            && !self.is_loading(&Slot::Series)
        {
            self.choose_featured(cx);
        }
        self.settle();
    }

    /// A successful lookup decides which Library rows exist; kept ones keep their items
    /// and place.
    fn libraries_loaded(
        &mut self,
        result: Result<Vec<Library>, SharedString>,
        cx: &mut Context<Self>,
    ) {
        let result = result.map(|libraries| {
            let first = (self.rows.iter())
                .position(|row| matches!(row.slot, Slot::Library(_)))
                .unwrap_or(self.rows.len());
            let mut old = self.rows.split_off(first);
            let slots: Vec<_> = libraries.into_iter().map(Slot::Library).collect();
            for slot in &slots {
                let id = slot.id();
                let kept = old.iter().position(|row| row.id == id);
                let mut row = match kept {
                    Some(ix) => old.remove(ix),
                    None => Row::new(slot.clone(), cx),
                };
                // the Library may have been renamed
                row.slot = slot.clone();
                self.rows.push(row);
            }
            for slot in slots {
                self.load(slot, cx);
            }
            Vec::new()
        });
        if let Some(row) = self.row_mut(&Slot::Libraries.id()) {
            row.section.finish(result);
        }
        self.settle();
    }

    /// Loading and error of each section the current layout uses.
    fn states(&self) -> impl Iterator<Item = (bool, Option<&SharedString>)> {
        (self.rows.iter())
            .filter(|row| self.uses(&row.slot))
            .map(|row| row.section.state())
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

    /// The cards `row` shows, in order.
    fn shown_items<'a>(&'a self, row: &'a Row) -> Vec<&'a Item> {
        let resumed = self.loaded(&Slot::ContinueWatching);
        let items = &row.section.data;
        match row.slot {
            Slot::NextUp => not_resumed(items, resumed).take(PER_ROW).collect(),
            Slot::Movies => not_resumed(items, resumed)
                // unstarted only
                .filter(|i| i.user_data.playback_position_ticks == 0)
                .take(PER_ROW)
                .collect(),
            Slot::Series => items.iter().take(PER_ROW).collect(),
            Slot::ContinueWatching | Slot::Libraries | Slot::Library(_) => items.iter().collect(),
        }
    }

    /// Puts row `row`'s keyboard on item `id`, then plays or opens it.
    fn activate(&mut self, row: &str, id: &str, play: bool, cx: &mut Context<Self>) {
        let Some(row_ix) = self.position(row) else {
            return;
        };
        let row = &self.rows[row_ix];
        let wide = row.slot.is_wide();
        let found = (self.shown_items(row).into_iter().enumerate())
            .find(|(_, item)| item.id == id)
            .map(|(ix, item)| (ix, item.clone()));
        let Some((ix, item)) = found else {
            return;
        };
        self.rows[row_ix].cursor.set(&item.id, ix);
        cx.emit(match play {
            true => Nav::Play(item),
            // an Episode's caption names its Series, so it opens that
            false if wide => Nav::Open(item.detail_target()),
            false => Nav::Open(item),
        });
    }

    fn row_key(&mut self, row: &str, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let Some(row_ix) = self.position(row) else {
            return;
        };
        let current = &self.rows[row_ix];
        let ids: Vec<String> = (self.shown_items(current).iter())
            .map(|i| i.id.clone())
            .collect();
        let Some(ix) = current.cursor.index(ids.iter().map(String::as_str)) else {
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
                let filled = |other: &usize| {
                    let row = &self.rows[*other];
                    self.draws(&row.slot) && !self.shown_items(row).is_empty()
                };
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

    /// `row`'s cards, the keyboard's one marked.
    fn cards(&self, row: &Row, window: &Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let items = self.shown_items(row);
        let focused = row
            .cursor
            .index(items.iter().map(|i| i.id.as_str()))
            .filter(|_| row.cursor.shown(window));
        let spoilers = *cx.global::<HideSpoilers>();
        items
            .iter()
            .enumerate()
            .map(|(ix, item)| {
                let click = |play: bool, cx: &mut Context<Self>| -> OnClick {
                    let (row, item) = (row.id.clone(), SharedString::from(&item.id));
                    Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
                        this.activate(&row, &item, play, cx)
                    }))
                };
                let (on_play, on_open) = (click(true, cx), click(false, cx));
                let slot = |width| card::CardSlot {
                    width,
                    focused: focused == Some(ix),
                };
                if !row.slot.is_wide() {
                    let slot = slot(size::poster_w());
                    return card::poster_card(&self.api, item, slot, on_play, on_open, window, cx);
                }
                // Continue Watching/Next Up stills give away unwatched Episodes
                let spoiler = spoilers.hides(item);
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
    fn page(&mut self, row: &str, next: bool, window: &mut Window) {
        let gutter = page();
        let Some(row) = self.row(row) else {
            return;
        };
        let (row, scroll) = (row.id.clone(), row.scroll.clone());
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
            scroll,
            from,
            to,
            start: Instant::now(),
        });
        window.refresh();
    }

    fn page_button(
        id: String,
        icon: IconName,
        row: SharedString,
        next: bool,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let tooltip = if next { "Next" } else { "Previous" };
        icon_button(ElementId::Name(id.into()), icon, tooltip, cx)
            .icon_xs()
            .ghost_disabled(disabled, cx)
            .on_click(cx.listener(move |this, _, window, _| this.page(&row, next, window)))
    }

    /// Moves the sliding row one frame along; requests the next frame until done.
    fn advance_paging(&mut self, window: &mut Window, cx: &App) {
        let Some(paging) = &self.paging else {
            return;
        };
        let t = if cx.reduce_motion() {
            1.
        } else {
            (paging.start.elapsed().as_secs_f32() / PAGE_ANIMATION.as_secs_f32()).min(1.)
        };
        let mut offset = paging.scroll.offset();
        offset.x = paging.from + (paging.to - paging.from) * ease_out_quint()(t);
        paging.scroll.set_offset(offset);
        if t < 1. {
            window.request_animation_frame();
        } else {
            self.paging = None;
        }
    }

    /// Why `id`'s row has no fresh data, with a Retry that asks for `slots` again.
    fn notice(
        id: &SharedString,
        slots: Vec<Slot>,
        error: &SharedString,
        retrying: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let message = format!("Could not load: {error}").into();
        let retry = cx.listener(move |this, _: &ClickEvent, _, cx| this.retry(&slots, cx));
        // the id keeps each row's Retry button distinct
        div()
            .id(SharedString::from(format!("{id}-error")))
            .child(error_banner(message, Box::new(retry), retrying, cx))
            .into_any_element()
    }

    /// Modern: the hero's two lists have no row of their own to say they failed.
    fn hero_failure(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.layout != HomeLayout::Modern {
            return None;
        }
        let failed: Vec<_> = [Slot::Movies, Slot::Series]
            .into_iter()
            .filter_map(|slot| {
                let error = self.row(&slot.id())?.section.error.clone()?;
                Some((slot, error))
            })
            .collect();
        let error = failed.first()?.1.clone();
        let retrying = self.is_loading(&Slot::Movies) || self.is_loading(&Slot::Series);
        let slots = failed.into_iter().map(|(slot, _)| slot).collect();
        let notice = Self::notice(&"row-featured".into(), slots, &error, retrying, cx);
        Some(failed_row(typography::title("Featured"), notice).into_any_element())
    }

    /// One Home row: its cards plus page arrows wired to its paging, or only why there
    /// are none.
    fn draw_row(row: &Row, cards: Vec<AnyElement>, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (id, scroll) = (row.id.clone(), row.scroll.clone());
        let title = typography::title(row.slot.title());
        let notice = row.section.error.as_ref().map(|error| {
            let slots = vec![row.slot.clone()];
            Self::notice(&id, slots, error, row.section.loading, cx)
        });
        if cards.is_empty() {
            return notice.map(|n| failed_row(title, n).into_any_element());
        }
        let (offset, max) = (scroll.offset().x, scroll.max_offset().x);
        // max is 0 until first layout; keep right arrow live then (click is a clamped no-op)
        let at_end = max > px(0.) && offset <= -max;
        let previous = Self::page_button(
            format!("{id}-prev"),
            IconName::ChevronLeft,
            id.clone(),
            false,
            offset >= px(0.),
            cx,
        );
        let next = Self::page_button(
            format!("{id}-next"),
            IconName::ChevronRight,
            id.clone(),
            true,
            at_end,
            cx,
        );
        let group = browse::group(SharedString::from(format!("{id}-browse")), &row.cursor, {
            let (this, row) = (cx.entity().downgrade(), id.clone());
            move |key, window, cx| {
                this.update(cx, |this, cx| this.row_key(&row, key, window, cx))
                    .ok();
            }
        });
        let strip = group.child(scroll_row(id, &scroll, cards));
        Some(
            paged_row(
                title,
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
        let hero = if modern { self.hero_carousel(cx) } else { None };
        let pool_loading = self.is_loading(&Slot::Movies) || self.is_loading(&Slot::Series);
        let drawn_rows: Vec<usize> = (0..self.rows.len())
            .filter(|&ix| self.draws(&self.rows[ix].slot))
            .collect();

        if hero.is_none()
            && drawn_rows
                .iter()
                .all(|&ix| self.shown_items(&self.rows[ix]).is_empty())
        {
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

        self.advance_paging(window, cx);
        let placeholder = (modern && hero.is_none() && pool_loading).then_some(HeroPlaceholder);
        let hero_failure = self.hero_failure(cx);
        // the rows' place among the page's children, after what sits above them
        let mut child = usize::from(placeholder.is_some())
            + usize::from(hero.is_some())
            + usize::from(hero_failure.is_some());
        let mut drawn = Vec::with_capacity(drawn_rows.len());
        for ix in drawn_rows {
            if self.rows[ix].cursor.take_reveal(window) {
                let row = &self.rows[ix];
                let items = self.shown_items(row);
                if let Some(at) = row.cursor.index(items.iter().map(|i| i.id.as_str())) {
                    // the keyboard wins over a slide in progress
                    self.paging.take_if(|paging| paging.row == row.id);
                    reveal_child(&row.scroll, at, Axis::Horizontal, page());
                    reveal_child(&self.page_scroll, child, Axis::Vertical, page());
                }
            }
            let row = &self.rows[ix];
            let cards = self.cards(row, window, cx);
            if let Some(element) = Self::draw_row(row, cards, cx) {
                drawn.push(element);
                child += 1;
            }
        }
        rows_page("home")
            .track_scroll(&self.page_scroll)
            .children(placeholder)
            .children(hero)
            .children(hero_failure)
            .children(drawn)
            .size_full()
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
mod row_tests {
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
