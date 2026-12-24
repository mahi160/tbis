use gpui_kit::component::{IconName, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::backdrop::backdrop;
use crate::components::button::primary_button;
use crate::components::detail::{
    cast_row, detail_header, genres_line, header_body, media_tags, meta_line,
};
use crate::components::layout::scroll_page;
use crate::components::status::{Status, inline_status};
use crate::components::toggle_button::{Toggle, toggle_button};
use crate::components::typography::{caption, paragraph, title};
use crate::design::{gap, size};
use crate::detail::{self, UserDataView};
use crate::jellyfin::{Api, Item, Kind, UserData, episode_code};
use crate::nav::Nav;

/// Movie or Episode detail: art, title, meta, overview, and a Play/Resume button.
/// An Episode shows its still instead of a poster, under its Series and code.
pub struct MovieView {
    api: Api,
    movie: Item,
    loading: bool,
    error: Option<SharedString>,
    mutation_error: Option<(String, bool, SharedString)>,
    mutations: detail::UserDataMutations,
    _load: Task<()>,
}

impl EventEmitter<Nav> for MovieView {}

impl UserDataView for MovieView {
    fn user_data(&mut self, id: &str) -> Option<&mut UserData> {
        (self.movie.id == id).then_some(&mut self.movie.user_data)
    }

    fn mutations(&mut self) -> &mut detail::UserDataMutations {
        &mut self.mutations
    }

    fn set_error(&mut self, id: &str, toggle: Toggle, error: SharedString) {
        self.mutation_error = Some((id.to_string(), matches!(toggle, Toggle::Favorite), error));
    }

    fn saved(&mut self, id: &str, toggle: Toggle, _: &mut Context<Self>) {
        if self
            .mutation_error
            .as_ref()
            .is_some_and(|(failed_id, favorite, _)| {
                failed_id == id && *favorite == matches!(toggle, Toggle::Favorite)
            })
        {
            self.mutation_error = None;
        }
    }
}

impl MovieView {
    pub fn new(api: Api, movie: Item, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            api,
            movie,
            loading: true,
            error: None,
            mutation_error: None,
            mutations: detail::UserDataMutations::default(),
            _load: Task::ready(()),
        };
        this.refresh(cx);
        this
    }

    /// The Movie or Episode shown.
    pub fn id(&self) -> &str {
        &self.movie.id
    }

    /// Whether a pushed change concerns this page.
    pub fn mentions(&self, ids: &[String]) -> bool {
        ids.contains(&self.movie.id)
    }

    /// Reloads full details (overview, runtime); keeps showing the current item until they arrive.
    pub fn refresh(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        let id = self.movie.id.clone();
        let mutation_snapshot = self.mutations.snapshot();
        self.loading = true;
        cx.notify();
        self._load = cx.spawn(async move |this, cx| {
            let result = api.item(&id).await;
            this.update(cx, |this, cx| {
                this.loading = false;
                match result {
                    Ok(mut details) => {
                        this.mutations.preserve_refresh(
                            &id,
                            &mutation_snapshot,
                            Some(&this.movie.user_data),
                            &mut details.user_data,
                        );
                        this.movie = details;
                        this.error = None;
                    }
                    Err(err) => this.error = Some(format!("Could not load movie: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        });
    }

    /// `Series · S01E03 · Aired 2024-05-01` above an Episode's title.
    fn episode_kicker(&self, cx: &App) -> impl IntoElement {
        let code = match (self.movie.parent_index_number, self.movie.index_number) {
            (Some(season), Some(episode)) => Some(episode_code(season, episode)),
            _ => None,
        };
        let aired = self
            .movie
            .premiere_date
            .as_deref()
            .and_then(|date| date.get(..10))
            .map(|day| format!("Aired {day}"));
        let parts: Vec<String> = [self.movie.series_name.clone(), code, aired]
            .into_iter()
            .flatten()
            .collect();
        caption(parts.join(" \u{b7} "), cx)
    }

    fn runtime_label(&self) -> Option<String> {
        Some(detail::runtime_label(self.movie.run_time_ticks?))
    }
}

impl Render for MovieView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resumed = self.movie.user_data.playback_position_ticks > 0;
        let runtime = self.runtime_label();
        let movie = self.movie.clone();

        let episode = self.movie.kind == Kind::Episode;
        let back = Box::new(cx.listener(|_, _, _, cx| cx.emit(Nav::Back)));
        let body = header_body()
            .gap(gap::item())
            .when(episode, |this| this.child(self.episode_kicker(cx)))
            .child(title(self.movie.display_name().to_string()))
            .children(meta_line(&self.movie, runtime, cx))
            .children(genres_line(&self.movie, cx))
            .children(media_tags(&self.movie, cx))
            .children(
                self.movie
                    .overview
                    .clone()
                    .map(|o| paragraph(o, 6).max_w(size::prose_max_w())),
            )
            .child(
                h_flex()
                    .gap(gap::item())
                    .child(
                        primary_button("movie-play", if resumed { "Resume" } else { "Play" })
                            .icon(IconName::Play)
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(Nav::Play(movie.clone()))
                            })),
                    )
                    .children([Toggle::Played, Toggle::Favorite].map(|toggle| {
                        let id = self.movie.id.clone();
                        toggle_button(
                            ("movie-toggle", toggle as usize),
                            toggle,
                            &self.movie.user_data,
                            cx,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let api = this.api.clone();
                            detail::toggle(this, &api, &id, toggle, cx)
                        }))
                    })),
            );
        let image = if episode {
            (
                self.api.wide_image_url(&self.movie),
                size::header_still_w(),
                size::header_still_h(),
            )
        } else {
            (
                self.api.poster_url(&self.movie),
                size::header_poster_w(),
                size::header_poster_h(),
            )
        };
        let header = detail_header(image, back, body, cx);

        let status = Status::pick(
            self.mutation_error
                .as_ref()
                .map(|(_, _, error)| error.clone())
                .or_else(|| self.error.clone()),
            self.loading,
            None,
        );

        scroll_page("movie-detail")
            .relative()
            .gap(gap::group())
            .children(
                self.api
                    .backdrop_url(&self.movie)
                    .map(|url| backdrop(url, cx)),
            )
            .child(header)
            .children(inline_status(status, cx))
            .children(cast_row(&self.api, &self.movie, cx))
    }
}
