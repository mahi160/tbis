use std::collections::HashMap;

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
use crate::components::toggle_button::{Toggle, toggle_button};
use crate::components::typography::{paragraph, title};
use crate::components::windowed::{RowsHandle, windowed_rows};
use crate::config::HideSpoilers;
use crate::design::{gap, page, size};
use crate::detail::{self, UserDataView};
use crate::jellyfin::{Api, Item, UserData, blurred, episode_code};
use crate::nav::Nav;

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
    error: Option<SharedString>,
    mutation_error: Option<(String, bool, SharedString)>,
    /// Kept by the view so Back from an Episode page lands where the user was.
    scroll: ScrollHandle,
    /// The keyboard's place in the Episode list, and where that list is on the page.
    cursor: Cursor,
    rows: RowsHandle,
    mutations: detail::UserDataMutations,
    _load: Task<()>,
    _next_up: Task<()>,
}

impl EventEmitter<Nav> for SeriesView {}

impl UserDataView for SeriesView {
    fn user_data(&mut self, id: &str) -> Option<&mut UserData> {
        if self.series.id == id {
            return Some(&mut self.series.user_data);
        }
        self.episodes
            .iter_mut()
            .find(|e| e.id == id)
            .map(|e| &mut e.user_data)
    }

    fn mutations(&mut self) -> &mut detail::UserDataMutations {
        &mut self.mutations
    }

    fn set_error(&mut self, id: &str, toggle: Toggle, error: SharedString) {
        self.mutation_error = Some((id.to_string(), matches!(toggle, Toggle::Favorite), error));
    }

    /// Whole-Series watched flips every Episode server-side; reload them.
    fn saved(&mut self, id: &str, toggle: Toggle, cx: &mut Context<Self>) {
        if self
            .mutation_error
            .as_ref()
            .is_some_and(|(failed_id, favorite, _)| {
                failed_id == id && *favorite == matches!(toggle, Toggle::Favorite)
            })
        {
            self.mutation_error = None;
        }
        if matches!(toggle, Toggle::Played) {
            if id == self.series.id {
                self.load_episodes(cx);
            }
            self.load_next_up(cx);
        }
    }

    fn failed(&mut self, id: &str, toggle: Toggle, cx: &mut Context<Self>) {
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
            mutation_error: None,
            scroll: ScrollHandle::new(),
            cursor: Cursor::new(cx),
            rows: RowsHandle::default(),
            mutations: detail::UserDataMutations::default(),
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

    /// Whether a pushed change concerns this page, including unloaded Episodes' seasons.
    pub fn mentions(&self, ids: &[String]) -> bool {
        ids.contains(&self.series.id)
            || self
                .seasons
                .iter()
                .chain(&self.episodes)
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
                    if let Ok(mut details) = details {
                        this.mutations.preserve_refresh(
                            &id,
                            &mutation_snapshot,
                            Some(&this.series.user_data),
                            &mut details.user_data,
                        );
                        this.series = details;
                    }
                    let next_up = next_up.ok().flatten();
                    let next_season = next_up.as_ref().and_then(|e| e.season_id.clone());
                    if this.mutations.watched_revision() == watched_revision
                        && !this.mutations.has_watched_pending()
                    {
                        this.next_up = next_up;
                    }
                    let selected = this.seasons.get(this.selected).map(|s| &s.id);
                    this.selected = selected
                        .and_then(|id| seasons.iter().position(|s| &s.id == id))
                        .or_else(|| {
                            seasons
                                .iter()
                                .position(|s| Some(&s.id) == next_season.as_ref())
                        })
                        .unwrap_or(0);
                    this.seasons = seasons;
                    this.error = None;
                    this.load_episodes(cx);
                }
                Err(err) => {
                    this.loading = false;
                    this.error = Some(format!("Could not load series: {err}").into());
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
            if let Ok(next_up) = api.next_up(&id).await {
                this.update(cx, |this, cx| {
                    if this.mutations.watched_revision() == mutation_revision
                        && !this.mutations.has_watched_pending()
                    {
                        this.next_up = next_up;
                    }
                    cx.notify();
                })
                .ok();
            }
        });
    }

    /// Asks again for whichever load failed.
    fn retry(&mut self, cx: &mut Context<Self>) {
        if self.loading {
            return;
        }
        if self.seasons.is_empty() {
            self.load_series(cx);
        } else {
            self.load_episodes(cx);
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
                    Err(err) => this.error = Some(format!("Could not load episodes: {err}").into()),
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

    fn toggle_button(
        &self,
        item: &Item,
        element_id: ElementId,
        toggle: Toggle,
        cx: &mut Context<Self>,
    ) -> Button {
        let id = item.id.clone();
        toggle_button(element_id, toggle, &item.user_data, cx).on_click(cx.listener(
            move |this, _, _, cx| {
                // gpui-kit Button doesn't stop the click; Episode row would play
                cx.stop_propagation();
                let api = this.api.clone();
                detail::toggle(this, &api, &id, toggle, cx)
            },
        ))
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
                        self.toggle_button(
                            &self.series,
                            ("series-toggle", toggle as usize).into(),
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
        let open = {
            let episode = episode.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                this.cursor.set(&episode.id, at);
                cx.emit(Nav::Open(episode.clone()))
            })
        };
        let play = {
            let episode = episode.clone();
            cx.listener(move |this, _: &ClickEvent, _, cx| {
                cx.stop_propagation(); // row itself opens the Episode page
                this.cursor.set(&episode.id, at);
                cx.emit(Nav::Play(episode.clone()))
            })
        };
        let progress = episode.user_data.played_percentage.filter(|p| *p > 0.);
        let number = episode
            .index_number
            .map(|n| format!("{n}. "))
            .unwrap_or_default();
        let runtime = episode
            .run_time_ticks
            .map(|t| format!("{} min", detail::minutes(t)));
        let spoiler = cx.global::<HideSpoilers>().0 && !episode.user_data.played;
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
        let toggle = self
            .toggle_button(
                episode,
                ElementId::Name(format!("episode-played-{}", episode.id).into()),
                Toggle::Played,
                cx,
            )
            // one Tab stop after the list, for the current row, not one per Episode
            .tab_stop(current);
        episode_row(row, focused, Box::new(open), Box::new(play), toggle, cx)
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
            self.mutation_error
                .as_ref()
                .map(|(_, _, error)| error.clone()),
            self.loading && none,
            // a failed load says so itself, with a Retry
            (none && self.error.is_none()).then(|| "No episodes".into()),
        );
        let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.retry(cx)));
        let failure = self
            .error
            .clone()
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
            .child(episodes)
            .children(cast_row(&self.api, &self.series, cx))
    }
}
