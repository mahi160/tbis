//! Watch stats page (user menu > Watch stats), computed from the server's played items.
//! The server keeps only each item's last play date and play count, so the
//! 7/30-day totals and the weekly chart count each item once, at its last play, on the
//! date it was in this device's time zone.

mod compute;

use chrono::Local;
use gpui_kit::component::{IconName, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::components::OnClick;
use crate::components::button::icon_button;
use crate::components::chart::bar_chart;
use crate::components::layout::{grow, page_header, scroll_page};
use crate::components::panel::stat_tile;
use crate::components::status::{Status, error_banner, inline_status};
use crate::components::typography::{caption, key_value, subheading};
use crate::design::{gap, size};
use crate::jellyfin::Api;
use crate::nav::Nav;
use compute::{WatchStats, hours_label};

pub struct StatsView {
    api: Api,
    stats: Option<WatchStats>,
    error: Option<SharedString>,
    _load: Task<()>,
}

impl StatsView {
    pub fn new(api: Api, cx: &mut Context<Self>) -> Self {
        let mut this = Self {
            api,
            stats: None,
            error: None,
            _load: Task::ready(()),
        };
        this.load(cx);
        this
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        let api = self.api.clone();
        self.error = None;
        cx.notify();
        self._load = cx.spawn(async move |this, cx| {
            // a long history is slow to decode and add up; dropping the page cancels both
            let result = cx
                .background_spawn(async move {
                    let items = api.played_items().await?;
                    let today = Local::now().date_naive();
                    anyhow::Ok(WatchStats::compute(&items, today, &Local))
                })
                .await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(stats) => this.stats = Some(stats),
                    Err(err) => this.error = Some(format!("Could not load stats: {err}").into()),
                }
                cx.notify();
            })
            .ok();
        });
    }
}

impl Render for StatsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = Status::pick(
            self.error.clone(),
            self.stats.is_none(),
            self.stats
                .as_ref()
                .filter(|s| s.movies + s.episodes == 0)
                .map(|_| "Nothing watched yet".into()),
        );
        let Some(stats) = self.stats.as_ref().filter(|_| status.is_none()) else {
            if let Some(error) = self.error.clone() {
                let retry: OnClick = Box::new(cx.listener(|this, _, _, cx| this.load(cx)));
                return v_flex().child(error_banner(error, retry, false, cx));
            }
            return v_flex().children(inline_status(status, cx));
        };
        v_flex()
            .gap(gap::group())
            .child(
                h_flex()
                    .flex_wrap()
                    .gap(gap::item())
                    .child(stat_tile("Last 7 days", hours_label(stats.last_7_days), cx))
                    .child(stat_tile(
                        "Last 30 days",
                        hours_label(stats.last_30_days),
                        cx,
                    ))
                    .child(stat_tile("All time", hours_label(stats.all_time), cx))
                    .child(stat_tile("Movies", stats.movies.to_string(), cx))
                    .child(stat_tile("Episodes", stats.episodes.to_string(), cx)),
            )
            .child(
                v_flex()
                    .gap(gap::item())
                    .child(subheading("Estimated hours per 7 days"))
                    .child(bar_chart(
                        "weekly-hours",
                        "Hours",
                        stats.weekly.clone(),
                        size::chart_h(),
                    )),
            )
            .when(!stats.top_series.is_empty(), |this| {
                this.child(
                    v_flex()
                        .gap(gap::item())
                        .child(subheading("Most-watched Series"))
                        .children(stats.top_series.iter().map(|(name, count)| {
                            key_value(name.clone(), format!("{count} episodes"), cx)
                        })),
                )
            })
    }
}

/// Own page with a Back button, opened from the user menu.
pub struct StatsPage {
    stats: Entity<StatsView>,
}

impl EventEmitter<Nav> for StatsPage {}

impl StatsPage {
    pub fn new(api: Api, cx: &mut Context<Self>) -> Self {
        Self {
            stats: cx.new(|cx| StatsView::new(api, cx)),
        }
    }
}

impl Render for StatsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .child(page_header(
                Some(
                    icon_button("stats-back", IconName::ArrowLeft, "Back", cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Nav::Back))),
                ),
                "Watch stats",
            ))
            .child(
                grow().child(
                    scroll_page("stats")
                        .pt(gap::item())
                        .gap(gap::group())
                        .child(caption(
                            "Estimates from the server's play history. All time is each runtime \
                             times its plays, once for an item only marked watched. Recent \
                             totals count each item once, at its last play, by this device's \
                             dates; each bar is 7 days from the date under it.",
                            cx,
                        ))
                        .child(self.stats.clone()),
                ),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::StatsView;
    use crate::jellyfin::{Api, Session};

    #[gpui_kit::test]
    fn a_failed_load_can_be_asked_again(cx: &mut TestAppContext) {
        let down = Arc::new(Mutex::new(true));
        let failing = down.clone();
        let http = FakeHttpClient::create(move |_| {
            let status = if *failing.lock().unwrap() { 500 } else { 200 };
            async move {
                Ok(Response::builder()
                    .status(status)
                    .body(AsyncBody::from(r#"{"Items":[]}"#.to_string()))?)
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
        let view = cx.new(|cx| StatsView::new(api, cx));
        cx.run_until_parked();
        assert!(view.read_with(cx, |view, _| view.error.is_some()));

        *down.lock().unwrap() = false;
        view.update(cx, |view, cx| view.load(cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(view.error.is_none() && view.stats.is_some());
        });
    }
}
