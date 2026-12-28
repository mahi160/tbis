use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::component::button::Button;
use gpui_kit::component::{IconName, h_flex};
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::backdrop::backdrop;
use crate::components::browse::{self, Cursor, Key, step};
use crate::components::button::primary_button;
use crate::components::detail::{
    cast_row, detail_header, genres_line, header_body, media_tags, meta_line,
};
use crate::components::episode::{EpisodeRow, episode_row};
use crate::components::layout::scroll_page;
use crate::components::status::{Status, episode_skeletons, error_banner, inline_status};
use crate::components::tabs::scrolling_tabs;
use crate::components::toggle_button::Toggle;
use crate::components::typography::{paragraph, title};
use crate::components::windowed::{RowsHandle, windowed_rows};
use crate::config::HideSpoilers;
use crate::design::{gap, page, size};
use crate::detail;
use crate::jellyfin::{Api, Item, UserData, blurred, episode_code};
use crate::nav::Nav;
use crate::user_data::{UserDataMutations, UserDataView};

/// The list a failed load was asking for.
#[derive(Clone, Copy)]
enum Load {
    Seasons,
    Episodes,
}

/// Series detail: header, season tabs, and the Episodes of the selected season.
pub struct SeriesView {
    api: Api,
    series: Item,
    seasons: Vec<Item>,
    selected: usize,
    episodes: Vec<Item>,
    /// Episode the Play button targets; None when the Series is fully watched.
    next_up: Option<Item>,
    loading: bool,
    /// What the error banner says, and what its Retry asks for again.
    error: Option<(Load, SharedString)>,
    /// The page works without these, so they fail apart from the lists.
    details_failed: bool,
    next_up_failed: bool,
    /// Kept by the view so Back from an Episode page lands where the user was.
    scroll: ScrollHandle,
    /// The keyboard's place in the Episode list, and where that list is on the page.
    cursor: Cursor,
    rows: RowsHandle,
    mutations: UserDataMutations,
    /// The Play button's focus, held here so it can come back from the Player.
    play_focus: FocusHandle,
    _load: Task<()>,
    _next_up: Task<()>,
}

impl EventEmitter<Nav> for SeriesView {}

impl UserDataView for SeriesView {
    fn api(&self) -> &Api {
        &self.api
    }

    fn user_data(&mut self, id: &str) -> Option<&mut UserData> {
        if self.series.id == id {
            return Some(&mut self.series.user_data);
        }
        self.episodes
            .iter_mut()
            .find(|e| e.id == id)
            .map(|e| &mut e.user_data)
    }

    fn mutations(&mut self) -> &mut UserDataMutations {
        &mut self.mutations
    }

    /// Whole-Series watched flips every Episode server-side; reload them.
    fn settled(&mut self, id: &str, toggle: Toggle, cx: &mut Context<Self>) {
        if matches!(toggle, Toggle::Played) {
            if id == self.series.id {
                self.load_episodes(cx);
            }
            self.load_next_up(cx);
        }
    }
}

impl SeriesView {
    pub fn new(api: Api, series: Item, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            api,
            series,
            seasons: Vec::new(),
            selected: 0,
            episodes: Vec::new(),
            next_up: None,
            loading: true,
            error: None,
            details_failed: false,
            next_up_failed: false,
            scroll: ScrollHandle::new(),
            cursor: Cursor::new(cx),
            rows: RowsHandle::default(),
            mutations: UserDataMutations::default(),
            play_focus: cx.focus_handle(),
            _load: Task::ready(()),
            _next_up: Task::ready(()),
        };
        this.load_series(cx);
        this
    }

    /// The Series shown.
    pub fn id(&self) -> &str {
        &self.series.id
    }

    pub fn failed(&self) -> bool {
        self.error.is_some() || self.partial_failure().is_some()
    }

    fn partial_failure(&self) -> Option<&'static str> {
        match (self.details_failed, self.next_up_failed) {
            (true, true) => Some("Could not load series details or the next Episode"),
            (true, false) => Some("Could not load series details"),
            (false, true) => Some("Could not load the next Episode"),
            (false, false) => None,
        }
    }

    /// Whether a pushed change concerns this page, including unloaded Episodes' seasons.
    pub fn mentions(&self, ids: &[String]) -> bool {
        ids.contains(&self.series.id)
            || self
                .seasons
                .iter()
                .chain(&self.episodes)
                // the Play button's Episode can be in a season not on screen
                .chain(&self.next_up)
                .any(|item| ids.contains(&item.id))
    }

    /// Details, seasons, and Next Up together; opens on Next Up's season, else the first.
    fn load_series(&mut self, cx: &mut Context<Self>) {
        self._next_up = Task::ready(());
        let api = self.api.clone();
        let id = self.series.id.clone();
        let mutation_snapshot = self.mutations.snapshot();
        let watched_revision = self.mutations.watched_revision();
        self.loading = true;
        cx.notify();
        self._load = cx.spawn(async move |this, cx| {
            let (details, seasons, next_up) =
                futures::join!(api.item(&id), api.seasons(&id), api.next_up(&id));
            this.update(cx, |this, cx| match seasons {
                Ok(seasons) => {
                    this.details_failed = details.is_err();
                    this.next_up_failed = next_up.is_err();
                    if let Ok(mut details) = details {
                        this.mutations.preserve_refresh(
                            &id,
                            &mutation_snapshot,
                            Some(&this.series.user_data),
                            &mut details.user_data,
                        );
                        this.series = details;
                    }
                    let next_season = (next_up.as_ref().ok().and_then(Option::as_ref))
                        .and_then(|e| e.season_id.clone());
                    // a failed lookup keeps what was known; only an answer says "none"
                    if let Ok(next_up) = next_up
                        && this.mutations.watched_revision() == watched_revision
                        && !this.mutations.has_watched_pending()
                    {
                        this.next_up = next_up;
                    }
                    let listed = |id: &String| seasons.iter().any(|s| &s.id == id);
                    // a Play button must not outlive its season
                    let removed: Vec<&String> = (this.seasons.iter())
                        .map(|s| &s.id)
                        .filter(|id| !listed(id))
                        .collect();
                    this.next_up.take_if(|episode| {
                        (episode.season_id.as_ref()).is_some_and(|id| removed.contains(&id))
                    });
                    let selected = this.seasons.get(this.selected).map(|s| s.id.clone());
                    this.selected = selected
                        .as_ref()
                        .and_then(|id| seasons.iter().position(|s| &s.id == id))
                        .or_else(|| {
                            seasons
                                .iter()
                                .position(|s| Some(&s.id) == next_season.as_ref())
                        })
                        .unwrap_or(0);
                    // another season's Episodes must not stand in while its own load
                    if seasons.get(this.selected).map(|s| &s.id) != selected.as_ref() {
                        this.episodes.clear();
                        this.cursor.clear();
                    }
                    this.seasons = seasons;
                    this.error = None;
                    this.load_episodes(cx);
                }
                Err(err) => {
                    this.loading = false;
                    let message = format!("Could not load series: {err}");
                    this.error = Some((Load::Seasons, message.into()));
                    cx.notify();
                }
            })
            .ok();
        });
    }

    /// Pushes may change metadata or the season list, not just the current Episodes.
    pub fn refresh_details(&mut self, cx: &mut Context<Self>) {
        self.load_series(cx);
    }

    /// Own task: `load_episodes` replaces `_load`, which would cancel this fetch.
    fn load_next_up(&mut self, cx: &mut Context<Self>) {
        let (api, id) = (self.api.clone(), self.series.id.clone());
        let mutation_revision = self.mutations.watched_revision();
        self._next_up = cx.spawn(async move |this, cx| {
            let result = api.next_up(&id).await;
            this.update(cx, |this, cx| {
                this.next_up_failed = result.is_err();
                if let Ok(next_up) = result
                    && this.mutations.watched_revision() == mutation_revision
                    && !this.mutations.has_watched_pending()
                {
                    this.next_up = next_up;
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// Asks again for whichever load failed.
    fn retry(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        match self.error {
            Some((Load::Episodes, _)) => self.load_episodes(cx),
            Some((Load::Seasons, _)) => self.load_series(cx),
            None if self.partial_failure().is_some() => self.load_series(cx),
            None => {}
        }
    }

    fn select_season(&mut self, index: usize, cx: &mut Context<Self>) {
        if index == self.selected || index >= self.seasons.len() {
            return;
        }
        self.selected = index;
        self.episodes.clear();
        self.cursor.clear();
        self.error = None;
        self.scroll_to_seasons();
        self.load_episodes(cx);
    }

    /// Scrolled past the season tabs, comes back up to them, so the new season starts
    /// at its first Episode.
    fn scroll_to_seasons(&self) {
        // the page's children: the backdrop when there is one, the header, the tabs
        let tabs = usize::from(self.api.backdrop_url(&self.series).is_some()) + 1;
        let Some(bounds) = self.scroll.bounds_for_item(tabs) else {
            return;
        };
        let top = bounds.top() - self.scroll.bounds().top() - gap::group();
        let mut offset = self.scroll.offset();
        if -offset.y > top {
            offset.y = -top;
            self.scroll.set_offset(offset);
        }
    }

    fn load_episodes(&mut self, cx: &mut Context<Self>) {
        let Some(season) = self.seasons.get(self.selected) else {
            self.loading = false;
            cx.notify();
            return;
        };
        let (api, series_id, season_id) =
            (self.api.clone(), self.series.id.clone(), season.id.clone());
        let mutation_snapshot = self.mutations.snapshot();
        self.loading = true;
        self._load = cx.spawn(async move |this, cx| {
            let result = api.episodes(&series_id, &season_id).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(mut episodes) => {
                        // a long season would otherwise be searched once per Episode
                        let previous: HashMap<&str, &UserData> = this
                            .episodes
                            .iter()
                            .map(|item| (item.id.as_str(), &item.user_data))
                            .collect();
                        for episode in &mut episodes {
                            let current = previous.get(episode.id.as_str()).copied();
                            this.mutations.preserve_refresh(
                                &episode.id,
                                &mutation_snapshot,
                                current,
                                &mut episode.user_data,
                            );
                        }
                        this.episodes = episodes;
                        this.error = None;
                    }
                    Err(err) => {
                        let message = format!("Could not load episodes: {err}");
                        this.error = Some((Load::Episodes, message.into()));
                    }
                }
                cx.notify();
            })
            .ok();
        });
        cx.notify();
    }

    fn season_label(season: &Item) -> String {
        match season.index_number {
            Some(0) => "Specials".into(),
            _ => season.name.clone(),
        }
    }

    /// `3 seasons`, from the loaded season list.
    fn seasons_label(&self) -> Option<String> {
        match self.seasons.len() {
            0 => None,
            1 => Some("1 season".into()),
            n => Some(format!("{n} seasons")),
        }
    }

    /// `Resume S01E03` / `Play S01E03` for the Next Up Episode.
    fn play_button(&self, cx: &mut Context<Self>) -> Option<Button> {
        let episode = self.next_up.clone()?;
        let verb = if episode.user_data.playback_position_ticks > 0 {
            "Resume"
        } else {
            "Play"
        };
        let label = match (episode.parent_index_number, episode.index_number) {
            (Some(season), Some(number)) => format!("{verb} {}", episode_code(season, number)),
            _ => verb.to_string(),
        };
        Some(
            primary_button("series-play", label)
                .icon(IconName::Play)
                .track_focus(&self.play_focus)
                .on_click(
                    cx.listener(move |_, _: &ClickEvent, _, cx| {
                        cx.emit(Nav::Play(episode.clone()))
                    }),
                ),
        )
    }

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let back = Box::new(cx.listener(|_, _, _, cx| cx.emit(Nav::Back)));
        let body = header_body()
            .gap(gap::item())
            .child(title(self.series.name.clone()))
            .children(meta_line(&self.series, self.seasons_label(), cx))
            .children(genres_line(&self.series, cx))
            .children(media_tags(&self.series, cx))
            .children(
                self.series
                    .overview
                    .clone()
                    .map(|o| paragraph(o, 4).max_w(size::prose_max_w())),
            )
            .child(
                h_flex()
                    .gap(gap::item())
                    .children(self.play_button(cx))
                    .children([Toggle::Played, Toggle::Favorite].map(|toggle| {
                        Self::toggle_button(
                            ("series-toggle", toggle as usize),
                            &self.series,
                            toggle,
                            cx,
                        )
                    })),
            );
        detail_header(
            (
                self.api.poster_url(&self.series),
                size::header_poster_sm_w(),
                size::header_poster_sm_h(),
            ),
            back,
            body,
            cx,
        )
    }

    fn cursor_index(&self) -> Option<usize> {
        self.cursor
            .index(self.episodes.iter().map(|e| e.id.as_str()))
    }

    fn key(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(at) = self.cursor_index() else {
            return;
        };
        match key {
            Key::Move(to) => {
                if let Some(next) = step(at, self.episodes.len(), 1, to) {
                    self.cursor.set(&self.episodes[next].id, next);
                    cx.notify();
                }
            }
            Key::Open => cx.emit(Nav::Open(self.episodes[at].clone())),
            Key::Play => cx.emit(Nav::Play(self.episodes[at].clone())),
        }
    }

    /// `current` is the row the keyboard would act on, `focused` whether to show it.
    fn render_episode(
        &self,
        at: usize,
        current: bool,
        focused: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let episode = &self.episodes[at];
        let [open, play] = browse::picks(
            |this: &mut Self| &mut this.cursor,
            at,
            Rc::new(episode.clone()),
            cx,
        );
        let play: OnClick = Box::new(move |event, window, cx| {
            cx.stop_propagation(); // row itself opens the Episode page
            play(event, window, cx)
        });
        let progress = episode.user_data.played_percentage.filter(|p| *p > 0.);
        let number = episode
            .index_number
            .map(|n| format!("{n}. "))
            .unwrap_or_default();
        let runtime = episode
            .run_time_ticks
            .map(|t| format!("{} min", detail::minutes(t)));
        let spoiler = cx.global::<HideSpoilers>().hides(episode);
        let still = self
            .api
            .poster_url(episode)
            .map(|url| if spoiler { blurred(&url) } else { url });

        let row = EpisodeRow {
            id: episode.id.clone().into(),
            still,
            title: format!("{number}{}", episode.display_name()),
            runtime,
            rating: episode.community_rating,
            overview: episode.overview.clone().filter(|_| !spoiler),
            progress,
            played: episode.user_data.played,
        };
        let toggle = Self::toggle_button(
            ElementId::Name(format!("episode-played-{}", episode.id).into()),
            episode,
            Toggle::Played,
            cx,
        )
        // one Tab stop after the list, for the current row, not one per Episode
        .tab_stop(current);
        episode_row(row, focused, open, play, toggle, cx)
    }
}

impl Render for SeriesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let current = self.cursor_index();
        if self.cursor.take_reveal(window)
            && let Some(at) = current
        {
            self.rows.reveal(&self.scroll, at, page());
        }
        let focused = current.filter(|_| self.cursor.shown(window));
        let seasons = (!self.seasons.is_empty()).then(|| {
            scrolling_tabs(
                "seasons",
                self.seasons.iter().map(Self::season_label),
                self.selected,
                cx.listener(|this, index: &usize, _, cx| this.select_season(*index, cx)),
            )
        });

        let none = self.episodes.is_empty();
        let status = Status::pick(
            self.mutations.error(),
            self.loading && none,
            // a failed load says so itself, with a Retry
            (none && self.error.is_none()).then(|| "No episodes".into()),
        );
        let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.retry(cx)));
        let failure = self
            .error
            .as_ref()
            .map(|(_, error)| error.clone())
            .or_else(|| self.partial_failure().map(SharedString::from))
            .map(|error| error_banner(error, retry, self.loading, cx));

        // only the Episodes in view are built, however long the season
        let rows = windowed_rows(
            &self.scroll,
            &self.rows,
            self.episodes.len(),
            current,
            gap::tight(),
            {
                let this = cx.entity();
                move |at, _, cx| {
                    this.update(cx, |this, cx| {
                        this.render_episode(at, current == Some(at), focused == Some(at), cx)
                    })
                }
            },
        );
        let episodes = browse::group("episodes", &self.cursor, {
            let this = cx.entity().downgrade();
            move |key, _, cx| {
                this.update(cx, |this, cx| this.key(key, cx)).ok();
            }
        })
        .child(rows);

        scroll_page("series-detail")
            .relative()
            .track_scroll(&self.scroll)
            .gap(gap::group())
            .children(
                self.api
                    .backdrop_url(&self.series)
                    .map(|url| backdrop(url, cx)),
            )
            .child(self.render_header(cx))
            .children(seasons)
            .children(failure)
            .children(match status {
                Some(Status::Loading) => Some(episode_skeletons().into_any_element()),
                status => inline_status(status, cx),
            })
            // no episodes, so nothing for Tab to stop on
            .children((!none).then_some(episodes))
            .children(cast_row(&self.api, &self.series, cx))
    }
}

#[cfg(test)]
mod tests;
