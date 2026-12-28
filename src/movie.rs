use gpui_kit::component::{IconName, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::backdrop::backdrop;
use crate::components::button::primary_button;
use crate::components::detail::{
    cast_row, detail_header, genres_line, header_body, media_tags, meta_line,
};
use crate::components::layout::scroll_page;
use crate::components::status::{Status, error_banner, inline_status};
use crate::components::toggle_button::Toggle;
use crate::components::typography::{caption, paragraph, title};
use crate::config::HideSpoilers;
use crate::design::{gap, size};
use crate::detail;
use crate::jellyfin::{Api, Item, Kind, UserData, blurred, episode_code};
use crate::nav::Nav;
use crate::user_data::{UserDataMutations, UserDataView};

/// Movie or Episode detail: art, title, meta, overview, and a Play/Resume button.
/// An Episode shows its still instead of a poster, under its Series and code.
pub struct MovieView {
    api: Api,
    movie: Item,
    loading: bool,
    error: Option<SharedString>,
    mutations: UserDataMutations,
    /// The Play button's focus, held here so it can come back from the Player.
    play_focus: FocusHandle,
    _load: Task<()>,
}

impl EventEmitter<Nav> for MovieView {}

impl UserDataView for MovieView {
    fn api(&self) -> &Api {
        &self.api
    }

    fn user_data(&mut self, id: &str) -> Option<&mut UserData> {
        (self.movie.id == id).then_some(&mut self.movie.user_data)
    }

    fn mutations(&mut self) -> &mut UserDataMutations {
        &mut self.mutations
    }
}

impl MovieView {
    pub fn new(api: Api, movie: Item, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            api,
            movie,
            loading: true,
            error: None,
            mutations: UserDataMutations::default(),
            play_focus: cx.focus_handle(),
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

    pub fn failed(&self) -> bool {
        self.error.is_some()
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
        let spoiler = cx.global::<HideSpoilers>().hides(&self.movie);
        let hide = |url: String| if spoiler { blurred(&url) } else { url };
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
                    .filter(|_| !spoiler)
                    .map(|o| paragraph(o, 6).max_w(size::prose_max_w())),
            )
            .child(
                h_flex()
                    .gap(gap::item())
                    .child(
                        primary_button("movie-play", if resumed { "Resume" } else { "Play" })
                            .icon(IconName::Play)
                            .track_focus(&self.play_focus)
                            .on_click(cx.listener(move |_, _: &ClickEvent, _, cx| {
                                cx.emit(Nav::Play(movie.clone()))
                            })),
                    )
                    .children([Toggle::Played, Toggle::Favorite].map(|toggle| {
                        Self::toggle_button(
                            ("movie-toggle", toggle as usize),
                            &self.movie,
                            toggle,
                            cx,
                        )
                    })),
            );
        let image = if episode {
            (
                self.api.wide_image_url(&self.movie).map(hide),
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

        let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.refresh(cx)));
        let failure = self
            .error
            .clone()
            .map(|error| error_banner(error, retry, self.loading, cx));
        let status = Status::pick(
            self.mutations.error(),
            self.loading && failure.is_none(),
            None,
        );

        scroll_page("movie-detail")
            .relative()
            .gap(gap::group())
            .children(
                self.api
                    .backdrop_url(&self.movie)
                    // the Series' backdrop gives nothing away; the Episode's own would
                    .map(|url| match self.movie.has_own_backdrop() {
                        true => hide(url),
                        false => url,
                    })
                    .map(|url| backdrop(url, cx)),
            )
            .child(header)
            .children(failure)
            .children(inline_status(status, cx))
            .children(cast_row(&self.api, &self.movie, cx))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui_kit::component::Root;
    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::MovieView;
    use crate::config::HideSpoilers;
    use crate::jellyfin::{Api, Item, Session};

    /// The image URLs an unwatched Episode's page asks for.
    fn images_asked(hide: bool, cx: &mut TestAppContext) -> Vec<String> {
        let episode = serde_json::json!({
            "Id": "e", "Name": "Twist", "Type": "Episode", "Overview": "He dies",
            "ImageTags": {"Primary": "still"}, "BackdropImageTags": ["own"],
        });
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (seen, details) = (asked.clone(), episode.clone());
        let http = FakeHttpClient::create(move |request| {
            let url = request.uri().to_string();
            let body = if url.contains("/Images/") {
                seen.lock().unwrap().push(url);
                String::new()
            } else {
                details.to_string()
            };
            async move { Ok(Response::builder().body(AsyncBody::from(body))?) }
        });
        let config = crate::config::unloadable();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&config, cx);
            cx.set_http_client(http.clone());
            cx.set_global(HideSpoilers(hide));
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
        let item: Item = serde_json::from_value(episode).unwrap();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|cx| MovieView::new(api, item, cx));
            Root::new(view, window, cx)
        });
        cx.run_until_parked();
        asked.lock().unwrap().clone()
    }

    #[gpui_kit::test]
    fn an_unwatched_episodes_art_is_only_asked_for_blurred(cx: &mut TestAppContext) {
        let asked = images_asked(true, cx);
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|url| url.contains("&blur=")), "{asked:?}");
    }

    #[gpui_kit::test]
    fn with_spoilers_shown_the_art_is_sharp(cx: &mut TestAppContext) {
        let asked = images_asked(false, cx);
        assert!(!asked.is_empty());
        assert!(asked.iter().all(|url| !url.contains("&blur=")), "{asked:?}");
    }

    #[gpui_kit::test]
    fn a_failed_load_reports_itself_until_a_retry_succeeds(cx: &mut TestAppContext) {
        let down = Arc::new(Mutex::new(true));
        let answers = down.clone();
        let http = FakeHttpClient::create(move |_| {
            let status = if *answers.lock().unwrap() { 500 } else { 200 };
            let body = r#"{"Id": "m", "Name": "Film"}"#;
            async move {
                Ok(Response::builder()
                    .status(status)
                    .body(AsyncBody::from(body.to_string()))?)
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
        let item = serde_json::from_value(serde_json::json!({"Id": "m", "Name": "Film"})).unwrap();
        let view = cx.new(|cx| MovieView::new(api, item, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.failed()));

        *down.lock().unwrap() = false;
        view.update(cx, |view, cx| view.refresh(cx));
        cx.run_until_parked();
        assert!(!view.read_with(cx, |view, _| view.failed()));
    }
}
