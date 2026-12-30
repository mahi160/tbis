//! The Modern layout's hero: which films it shows, their rotation and the carousel.

use std::time::Duration;

use futures::stream::{FuturesUnordered, StreamExt as _};
use gpui_kit::*;

use super::{HomeView, Slot};
use crate::components::OnClick;
use crate::components::detail::tag_labels;
use crate::components::hero::{Hero, HeroCarousel, Peek, SIDES};
use crate::config::HomeLayout;
use crate::detail::runtime_label;
use crate::jellyfin::{Item, Kind};
use crate::nav::Nav;

/// Films and Series in the Modern hero carousel, at most.
pub(super) const HERO_SLIDES: usize = 8;
/// How long a hero slide shows before the next, unless the pointer is on it.
const HERO_DWELL: Duration = Duration::from_secs(8);

/// Which hero slide shows, and which way the strip last moved to it.
#[derive(Default)]
pub(super) struct Carousel {
    pub(super) active: usize,
    /// 1 forward, -1 back, 0 shown in place (first load).
    pub(super) direction: i32,
    /// Keys the slide animation; bumped per slide change.
    pub(super) generation: usize,
    /// Keys the active dot's fill; bumped per countdown restart.
    pub(super) cycle: usize,
    /// Pointer on the hero; the countdown waits.
    pub(super) hovered: bool,
    /// Stopped with the pause button, until Resume; lasts as long as the session.
    pub(super) paused: bool,
}

impl HomeView {
    /// Slides to hero slide `ix`, the short way round.
    pub(super) fn show_slide(&mut self, ix: usize, cx: &mut Context<Self>) {
        let count = self.featured.len();
        if ix == self.hero.active || ix >= count {
            return;
        }
        let ahead = (ix + count - self.hero.active) % count;
        self.hero.direction = if ahead * 2 <= count { 1 } else { -1 };
        self.hero.active = ix;
        self.hero.generation += 1;
        cx.notify();
    }

    /// Shows a slide the user picked and gives it a full wait.
    fn pick_slide(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.show_slide(ix, cx);
        self.advance = None;
        cx.notify();
    }

    /// Starts or drops the wait for the next slide to match what `render` sees; a
    /// restarted wait is always a full one.
    pub(super) fn sync_rotation(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // a minimized window may not be drawn again, so deactivation can't wait for one
        self.activation.get_or_insert_with(|| {
            cx.observe_window_activation(window, |this, window, cx| {
                if !window.is_window_active() {
                    this.advance = None;
                }
                cx.notify();
            })
        });
        let rotate = self.layout == HomeLayout::Modern
            && self.shown
            && self.featured.len() > 1
            && !self.hero.paused
            && !self.hero.hovered
            && !self.hero_focus.contains_focused(window, cx)
            // a dot also keeps the focus a click gave it; only the keyboard is still there
            && !(window.last_input_was_keyboard()
                && self.hero_dots_focus.contains_focused(window, cx))
            && window.is_window_active()
            && !cx.reduce_motion();
        if !rotate {
            self.advance = None;
        } else if self.advance.is_none() {
            self.hero.cycle += 1;
            self.advance = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(HERO_DWELL).await;
                this.update(cx, |this, cx| {
                    this.advance = None;
                    let next = (this.hero.active + 1) % this.featured.len().max(1);
                    this.show_slide(next, cx);
                })
                .ok();
            }));
        }
    }

    /// Picks the slides from the two lists, then fetches each in full: list items carry
    /// no overview, age rating or streams. A failed lookup keeps the list item.
    pub(super) fn choose_featured(&mut self, cx: &mut Context<Self>) {
        let active = self.featured.get(self.hero.active).map(|f| f.id.clone());
        let movies = self.loaded(&Slot::Movies);
        let picked: Vec<Item> = interleave(movies, self.loaded(&Slot::Series))
            .into_iter()
            // a slide already detailed stays so until its new details arrive
            .map(|item| {
                let old = self.featured.iter().find(|old| old.id == item.id);
                old.cloned().unwrap_or(item)
            })
            .collect();
        self.hero.active = active
            .and_then(|id| picked.iter().position(|f| f.id == id))
            .unwrap_or(0);
        self.hero.direction = 0;
        // a reload that brings the same films back (e.g. after a pushed change) must
        // not restart the countdown
        if !picked
            .iter()
            .map(|f| &f.id)
            .eq(self.featured.iter().map(|f| &f.id))
        {
            self.advance = None;
        }
        self.featured = picked;

        let api = self.api.clone();
        let ids: Vec<_> = self.featured.iter().map(|f| f.id.clone()).collect();
        self._enrich = cx.spawn(async move |this, cx| {
            let mut lookups: FuturesUnordered<_> = ids
                .into_iter()
                .map(|id| {
                    let api = api.clone();
                    cx.background_spawn(async move { api.item(&id).await })
                })
                .collect();
            while let Some(result) = lookups.next().await {
                let Ok(full) = result else {
                    continue;
                };
                let updated = this.update(cx, |this, cx| {
                    if let Some(slide) = this.featured.iter_mut().find(|f| f.id == full.id) {
                        *slide = full;
                        cx.notify();
                    }
                });
                if updated.is_err() {
                    return;
                }
            }
        });
    }

    /// Plays or opens a Hero film, looked up by id so a slide carries no copy of it.
    fn featured_click(film: &Item, play: bool, cx: &mut Context<Self>) -> OnClick {
        let id = SharedString::from(&film.id);
        Box::new(cx.listener(move |this, _: &ClickEvent, _, cx| {
            if let Some(film) = this.featured.iter().find(|f| id == f.id.as_str()) {
                cx.emit(match play {
                    true => Nav::Play(film.clone()),
                    false => Nav::Open(film.clone()),
                });
            }
        }))
    }

    /// The Modern hero: the active film's slide between its neighbours, with dots.
    pub(super) fn hero_carousel(&self, cx: &mut Context<Self>) -> Option<HeroCarousel> {
        let films = &self.featured;
        let slide = |film: &Item, cx: &mut Context<Self>| Hero {
            backdrop: self.api.backdrop_url(film),
            logo: self.api.logo_url(film),
            title: film.name.clone().into(),
            facts: [
                film.production_year.map(|year| year.to_string()),
                // a Series' runtime is one Episode's
                film.run_time_ticks
                    .filter(|_| film.kind != Kind::Series)
                    .map(runtime_label),
            ]
            .into_iter()
            .flatten()
            .map(Into::into)
            .collect(),
            rating: film.community_rating,
            tags: tag_labels(film).into_iter().map(Into::into).collect(),
            overview: film.overview.clone().map(Into::into),
            on_play: Self::featured_click(film, true, cx),
            on_more: Self::featured_click(film, false, cx),
            play_focus: self.hero_play_focus.clone(),
        };
        let active = films.get(self.hero.active)?;
        let dots = films
            .iter()
            .enumerate()
            .map(|(ix, film)| -> (SharedString, OnClick) {
                let on_click =
                    cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_slide(ix, cx));
                (film.name.clone().into(), Box::new(on_click))
            })
            .collect();
        let count = films.len();
        let peek = |ix: usize, cx: &mut Context<Self>| Peek {
            backdrop: self.api.backdrop_url(&films[ix]),
            title: films[ix].name.clone().into(),
            on_click: Box::new(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.pick_slide(ix, cx)),
            ),
        };
        let sides = (count > 1).then(|| {
            SIDES.map(|offset| {
                let ix = (self.hero.active as i32 + offset).rem_euclid(count as i32);
                peek(ix as usize, cx)
            })
        });
        let on_hover = cx.listener(|this, hovered: &bool, _, cx| {
            this.hero.hovered = *hovered;
            cx.notify();
        });
        let on_pause = cx.listener(|this, _: &ClickEvent, _, cx| {
            this.hero.paused = !this.hero.paused;
            cx.notify();
        });
        Some(HeroCarousel {
            slide: slide(active, cx),
            sides,
            direction: self.hero.direction,
            active: self.hero.active,
            generation: self.hero.generation,
            cycle: self.hero.cycle,
            dwell: self.advance.is_some().then_some(HERO_DWELL),
            dots,
            on_hover: Box::new(on_hover),
            paused: self.hero.paused,
            on_pause: Box::new(on_pause),
            focus: self.hero_focus.clone(),
            dots_focus: self.hero_dots_focus.clone(),
        })
    }
}

/// Up to `HERO_SLIDES` unstarted films and Series, alternating; the longer list fills the rest.
fn interleave(movies: &[Item], series: &[Item]) -> Vec<Item> {
    let mut movies = movies
        .iter()
        .filter(|film| film.user_data.playback_position_ticks == 0)
        .peekable();
    let mut series = series.iter().peekable();
    let mut picked = Vec::with_capacity(HERO_SLIDES);
    while picked.len() < HERO_SLIDES && (movies.peek().is_some() || series.peek().is_some()) {
        picked.extend(movies.next().cloned());
        if picked.len() < HERO_SLIDES {
            picked.extend(series.next().cloned());
        }
    }
    picked
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui_kit::{AppContext as _, Task, TestAppContext};

    use super::{HomeView, Slot, interleave};
    use crate::config::HomeLayout;
    use crate::jellyfin::{Api, Item, Session};

    #[gpui_kit::test]
    fn a_reload_with_the_same_films_keeps_the_countdown(cx: &mut TestAppContext) {
        let session = Session {
            server: "http://127.0.0.1:1".into(),
            user_id: "u".into(),
            user_name: "test".into(),
            token: "tok".into(),
        };
        let (expired, _) = futures::channel::mpsc::unbounded();
        let http = Arc::new(gpui_kit_native_http::ReqwestClient::new());
        let server = session.server.clone();
        let api = Api::new(http, session, server, "device".into(), expired);
        let home = cx.new(|cx| HomeView::new(api, HomeLayout::Modern, cx));

        home.update(cx, |this, cx| {
            let films = |this: &mut HomeView, ids: [&str; 2]| {
                let row = this.row_mut(&Slot::Movies.id()).unwrap();
                row.section.data = ids.map(|id| item(id, 0)).into();
            };
            films(this, ["m1", "m2"]);
            this.choose_featured(cx);
            // a wait is running
            this.advance = Some(Task::ready(()));

            this.choose_featured(cx);
            assert!(this.advance.is_some());

            films(this, ["m3", "m2"]);
            this.choose_featured(cx);
            assert!(this.advance.is_none());
            // the slides' details are not what is under test
            this._enrich = Task::ready(());
        });
    }

    fn item(id: &str, position: u64) -> Item {
        serde_json::from_value(serde_json::json!({
            "Id": id, "Name": id,
            "UserData": {"PlaybackPositionTicks": position},
        }))
        .unwrap()
    }

    fn ids(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.id.as_str()).collect()
    }

    #[test]
    fn the_hero_alternates_and_skips_started_films() {
        let movies = [item("m1", 0), item("started", 9), item("m2", 0)];
        let series = [item("s1", 0)];
        assert_eq!(ids(&interleave(&movies, &series)), ["m1", "s1", "m2"]);
        // one list is enough when the other has nothing
        assert_eq!(ids(&interleave(&[], &series)), ["s1"]);
    }
}
