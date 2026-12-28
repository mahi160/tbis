//! What `AppView` draws.

use super::*;
use crate::components::image_cache::cached_images;
use crate::components::layout::{grow, screen};
use crate::components::status::{conflict_banner, error_banner};
use crate::design;
use crate::shortcuts::ShowShortcuts;

/// Fixed-width digits app-wide, so timecodes and counters don't jitter as they tick.
fn tabular_figures() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let screen = self.render_screen(cx);
        cached_images(&self.images, screen).size_full()
    }
}

impl AppView {
    fn render_screen(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (content, backdrop) = match &self.screen {
            Screen::Login { view, .. } => (view.clone().into_any_element(), None),
            Screen::Main(main) => {
                let visible = main.visible(cx);
                let home_shown = matches!(visible, Visible::Tab(Tab::Home));
                main.home.update(cx, |home, _| home.set_shown(home_shown));
                // only a tab page sits on the Library backdrop
                let backdrop = (self.config.settings.backdrops.0
                    && matches!(visible, Visible::Tab(_)))
                .then(|| main.backdrops.clone());
                let content = match visible {
                    // the Player takes the whole window: no title bar or banners
                    Visible::Player(player) => {
                        return div()
                            .size_full()
                            .font_features(tabular_figures())
                            .on_action(|_: &ShowShortcuts, window, cx| shortcuts::open(window, cx))
                            .child(player.clone())
                            .into_any_element();
                    }
                    Visible::Search => main.search.clone().into_any_element(),
                    Visible::OffTab(view) | Visible::Detail(view) => view.into_any_element(),
                    Visible::Tab(Tab::Home) => main.home.clone().into_any_element(),
                    Visible::Tab(Tab::Movies) => main.movies.clone().into_any_element(),
                    Visible::Tab(Tab::Series) => main.series.clone().into_any_element(),
                };
                (content, backdrop)
            }
        };

        let conflicted = self.mpv_conf.read(cx).conflicted();
        let warning = self.mpv_conf.read(cx).error().map(|error| {
            let draft = self.mpv_conf.clone();
            let banner = if conflicted {
                let other = draft.clone();
                conflict_banner(
                    error,
                    Box::new(move |_, window, cx| {
                        draft.update(cx, |draft, cx| draft.keep_file(window, cx));
                    }),
                    Box::new(move |_, _, cx| {
                        other.update(cx, MpvConfigDraft::replace);
                    }),
                    cx,
                )
            } else {
                let retry = Box::new(move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
                    draft.update(cx, MpvConfigDraft::retry);
                });
                error_banner(error, retry, false, cx)
            };
            banner.px(design::page())
        });
        screen(cx)
            .font_features(tabular_figures())
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::focus_search))
            .on_action(cx.listener(|this, _: &GoBack, window, cx| this.go_back(window, cx)))
            .on_action(cx.listener(|this, _: &ShowHome, window, cx| this.select_tab(0, window, cx)))
            .on_action(
                cx.listener(|this, _: &ShowMovies, window, cx| this.select_tab(1, window, cx)),
            )
            .on_action(
                cx.listener(|this, _: &ShowSeries, window, cx| this.select_tab(2, window, cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| this.go_back(window, cx)),
            )
            .on_action(|_: &ShowShortcuts, window, cx| shortcuts::open(window, cx))
            .child(self.render_title_bar(cx))
            .children(warning)
            .child(
                grow()
                    .relative()
                    .track_focus(&self.page_focus)
                    .children(backdrop)
                    .child(content),
            )
            .into_any_element()
    }
}
