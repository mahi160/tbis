//! Detail pages over the current tab: the open stack, plus recently closed pages kept
//! so reopening one is instant.

use std::rc::Rc;

use gpui_kit::*;

use crate::freshness::Freshness;
use crate::movie::MovieView;
use crate::series::SeriesView;

/// Closed Movie and Series pages kept for reopening.
const KEPT: usize = 16;

/// A detail page app.rs can reopen and reload without knowing its type. Pages
/// without an item of their own (Settings, Stats) are plain `AnyView`s.
pub(super) trait DetailPage: 'static {
    fn view(&self) -> AnyView;
    /// Whether this page shows item `id`.
    fn shows(&self, id: &str, cx: &App) -> bool;
    /// Whether a pushed change to `ids` concerns this page.
    fn mentions(&self, ids: &[String], cx: &App) -> bool;
    /// Reloads everything the page shows.
    fn reload(&self, cx: &mut App);
    /// Whether some of what it shows did not load, so reopening it must ask again.
    fn failed(&self, cx: &App) -> bool;
}

impl DetailPage for AnyView {
    fn view(&self) -> AnyView {
        self.clone()
    }

    fn shows(&self, _: &str, _: &App) -> bool {
        false
    }

    fn mentions(&self, _: &[String], _: &App) -> bool {
        false
    }

    fn reload(&self, _: &mut App) {}

    fn failed(&self, _: &App) -> bool {
        false
    }
}

impl DetailPage for Entity<MovieView> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn shows(&self, id: &str, cx: &App) -> bool {
        self.read(cx).id() == id
    }

    fn mentions(&self, ids: &[String], cx: &App) -> bool {
        self.read(cx).mentions(ids)
    }

    fn reload(&self, cx: &mut App) {
        self.update(cx, |view, cx| view.refresh(cx));
    }

    fn failed(&self, cx: &App) -> bool {
        self.read(cx).failed()
    }
}

impl DetailPage for Entity<SeriesView> {
    fn view(&self) -> AnyView {
        self.clone().into()
    }

    fn shows(&self, id: &str, cx: &App) -> bool {
        self.read(cx).id() == id
    }

    fn mentions(&self, ids: &[String], cx: &App) -> bool {
        self.read(cx).mentions(ids)
    }

    fn reload(&self, cx: &mut App) {
        self.update(cx, |view, cx| view.refresh_details(cx));
    }

    fn failed(&self, cx: &App) -> bool {
        self.read(cx).failed()
    }
}

/// Which tab a detail page is part of, decided by whoever opens it.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Placement {
    /// Movie and Series pages stay under the tab they were opened from.
    UnderTab,
    /// Settings and Watch stats belong to no tab.
    OffTab,
}

struct Detail {
    page: Rc<dyn DetailPage>,
    placement: Placement,
    freshness: Freshness,
    /// What had the keyboard when this page opened; Back gives it back.
    return_focus: Option<FocusHandle>,
    // kept alive so Nav (and e.g. Settings changes) from the page keep arriving
    _subscriptions: Vec<Subscription>,
}

#[derive(Default)]
pub(super) struct Details {
    /// Open pages, innermost last; Back pops one (e.g. Episode back to its Series).
    stack: Vec<Detail>,
    /// Pages kept for reopening, oldest first; may include open ones.
    kept: Vec<Rc<dyn DetailPage>>,
}

impl Details {
    pub(super) fn len(&self) -> usize {
        self.stack.len()
    }

    pub(super) fn is_empty(&self) -> bool {
        self.stack.is_empty()
    }

    /// The page on top, if any.
    pub(super) fn shown(&self) -> Option<AnyView> {
        self.stack.last().map(|detail| detail.page.view())
    }

    fn is_open(&self, page: &dyn DetailPage) -> bool {
        let id = page.view().entity_id();
        self.stack
            .iter()
            .any(|detail| detail.page.view().entity_id() == id)
    }

    /// A kept, closed page of type `V` showing item `id`, made the newest.
    pub(super) fn reopen<V: 'static>(&mut self, id: &str, cx: &App) -> Option<Entity<V>> {
        let ix = self.kept.iter().position(|page| {
            page.shows(id, cx) && page.view().downcast::<V>().is_ok() && !self.is_open(&**page)
        })?;
        let page = self.kept.remove(ix);
        let view = page.view().downcast::<V>().ok();
        self.kept.push(page);
        view
    }

    pub(super) fn placement(&self) -> Option<Placement> {
        self.stack.last().map(|detail| detail.placement)
    }

    /// Opens `page` on top; a Movie or Series page stays reopenable after it closes.
    pub(super) fn push(
        &mut self,
        page: Rc<dyn DetailPage>,
        placement: Placement,
        freshness: Freshness,
        return_focus: Option<FocusHandle>,
        subscriptions: Vec<Subscription>,
    ) {
        let id = page.view().entity_id();
        if placement == Placement::UnderTab
            && !self.kept.iter().any(|kept| kept.view().entity_id() == id)
        {
            self.kept.push(page.clone());
            if self.kept.len() > KEPT {
                self.kept.remove(0);
            }
        }
        self.stack.push(Detail {
            page,
            placement,
            freshness,
            return_focus,
            _subscriptions: subscriptions,
        });
    }

    /// Keeps `subscription` alive with the page on top.
    pub(super) fn hold(&mut self, subscription: Subscription) {
        if let Some(detail) = self.stack.last_mut() {
            detail._subscriptions.push(subscription);
        }
    }

    /// Closes the page on top; returns what had the keyboard when it opened.
    pub(super) fn pop(&mut self) -> Option<FocusHandle> {
        let return_focus = self.stack.last_mut()?.return_focus.take();
        self.truncate(self.stack.len() - 1);
        return_focus
    }

    /// Removes an open page of type `V`, wherever it is; returns where it was. For
    /// pages that are not kept for reopening.
    pub(super) fn remove<V: 'static>(&mut self) -> Option<usize> {
        let at = self
            .stack
            .iter()
            .position(|detail| detail.page.view().downcast::<V>().is_ok())?;
        self.stack.remove(at);
        Some(at)
    }

    /// Closes pages above the first `len`; a stale one is not kept for reopening.
    pub(super) fn truncate(&mut self, len: usize) {
        for detail in self.stack.drain(len.min(self.stack.len())..) {
            if !detail.freshness.is_loaded() {
                let id = detail.page.view().entity_id();
                self.kept.retain(|page| page.view().entity_id() != id);
            }
        }
    }

    pub(super) fn mark_stale(&mut self) {
        for detail in &mut self.stack {
            detail.freshness.mark_stale();
        }
    }

    /// After missed pushes nothing kept can be trusted: forgets closed pages and marks
    /// open ones stale.
    pub(super) fn resync(&mut self) {
        let kept = std::mem::take(&mut self.kept);
        self.kept = kept
            .into_iter()
            .filter(|page| self.is_open(&**page))
            .collect();
        self.mark_stale();
    }

    /// Reloads every open or kept page a pushed change to `ids` concerns.
    pub(super) fn reload_mentioning(&self, ids: &[String], cx: &mut App) {
        // open pages may have outlived their kept entry
        let open = self.stack.iter().map(|detail| &detail.page).filter(|page| {
            let id = page.view().entity_id();
            !self.kept.iter().any(|kept| kept.view().entity_id() == id)
        });
        for page in self.kept.iter().chain(open) {
            if page.mentions(ids, cx) {
                page.reload(cx);
            }
        }
    }

    /// Reloads the page on top when stale; `false` when no page is open.
    pub(super) fn refresh_shown_if_stale(&mut self, cx: &mut App) -> bool {
        let Some(detail) = self.stack.last_mut() else {
            return false;
        };
        if detail.freshness.needs_reload(cx) {
            detail.freshness.mark_loaded();
            detail.page.reload(cx);
        }
        true
    }
}
