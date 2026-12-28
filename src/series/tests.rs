//! The Series page across refreshes of a fake server whose seasons change under it.

use std::sync::{Arc, Mutex};

use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
use gpui_kit::{AppContext as _, Entity, TestAppContext};
use serde_json::{Value, json};

use super::SeriesView;
use crate::components::toggle_button::Toggle;
use crate::jellyfin::{Api, Item, Session};
use crate::user_data::toggle;

#[derive(Default)]
struct Server {
    /// (id, name), in server order; season `sN` has the one episode `eN`.
    seasons: Vec<(&'static str, &'static str)>,
    /// Episode id and season id of the Next Up answer.
    next_up: Option<(&'static str, &'static str)>,
    /// Requests whose path holds one of these fail.
    failing: Vec<&'static str>,
    /// Every path asked for.
    asked: Vec<String>,
}

impl Server {
    fn answer(&self, path: &str) -> (u16, Value) {
        if self.failing.iter().any(|part| path.contains(part)) {
            return (500, Value::Null);
        }
        let episode = |id: &str, season: &str| json!({"Id": id, "Name": id, "SeasonId": season});
        let items: Vec<Value> = if path.contains("/Seasons") {
            (self.seasons.iter().enumerate())
                .map(|(at, (id, name))| json!({"Id": id, "Name": name, "IndexNumber": at + 1}))
                .collect()
        } else if let Some((_, after)) = path.split_once("seasonId=") {
            let season = after.split('&').next().unwrap();
            vec![episode(&season.replace('s', "e"), season)]
        } else if path.starts_with("/Shows/NextUp") {
            (self.next_up.iter())
                .map(|(id, season)| episode(id, season))
                .collect()
        } else {
            return (
                200,
                json!({"Id": "show", "Name": "Show", "Overview": "About"}),
            );
        };
        (200, json!({ "Items": items }))
    }
}

fn open(server: Server, cx: &mut TestAppContext) -> (Entity<SeriesView>, Arc<Mutex<Server>>) {
    let server = Arc::new(Mutex::new(server));
    let handler = server.clone();
    let http = FakeHttpClient::create(move |request| {
        let path = request.uri().path_and_query().unwrap().to_string();
        let (status, body) = {
            let mut server = handler.lock().unwrap();
            server.asked.push(path.clone());
            server.answer(&path)
        };
        async move {
            let body = AsyncBody::from(body.to_string());
            Ok(Response::builder().status(status).body(body)?)
        }
    });
    let session = Session {
        server: "http://jellyfin.test".into(),
        user_id: "u".into(),
        user_name: "test".into(),
        token: "tok".into(),
    };
    let (expired, _) = futures::channel::mpsc::unbounded();
    let server_url = session.server.clone();
    let api = Api::new(http, session, server_url, "device".into(), expired);
    let series: Item = serde_json::from_value(json!({"Id": "show", "Name": "Show"})).unwrap();
    let view = cx.new(|cx| SeriesView::new(api, series, cx));
    cx.run_until_parked();
    (view, server)
}

fn two_seasons() -> Server {
    Server {
        seasons: vec![("s1", "Season 1"), ("s2", "Season 2")],
        next_up: Some(("e2", "s2")),
        ..Server::default()
    }
}

fn refresh(view: &Entity<SeriesView>, cx: &mut TestAppContext) {
    view.update(cx, |view, cx| view.refresh_details(cx));
    cx.run_until_parked();
}

fn episodes(view: &Entity<SeriesView>, cx: &mut TestAppContext) -> Vec<String> {
    view.read_with(cx, |view, _| {
        view.episodes.iter().map(|e| e.id.clone()).collect()
    })
}

#[gpui_kit::test]
fn a_removed_season_takes_its_episodes_and_play_target_with_it(cx: &mut TestAppContext) {
    let (view, server) = open(two_seasons(), cx);
    assert_eq!(episodes(&view, cx), ["e2"]);

    // Next Up's lookup fails too, so only the season list says the target is gone
    *server.lock().unwrap() = Server {
        seasons: vec![("s1", "Season 1")],
        failing: vec!["/Episodes"],
        ..Server::default()
    };
    refresh(&view, cx);
    assert!(episodes(&view, cx).is_empty());
    view.read_with(cx, |view, _| assert!(view.next_up.is_none()));

    server.lock().unwrap().seasons.clear();
    refresh(&view, cx);
    assert!(episodes(&view, cx).is_empty());
}

#[gpui_kit::test]
fn a_reordered_season_keeps_its_episodes_while_they_reload(cx: &mut TestAppContext) {
    let (view, server) = open(two_seasons(), cx);
    {
        let mut server = server.lock().unwrap();
        server.seasons.reverse();
        server.failing = vec!["/Episodes"];
    }
    refresh(&view, cx);
    assert_eq!(episodes(&view, cx), ["e2"]);
    view.read_with(cx, |view, _| {
        assert_eq!(view.seasons[view.selected].id, "s2")
    });
}

#[gpui_kit::test]
fn retry_asks_for_the_list_that_failed(cx: &mut TestAppContext) {
    let (view, server) = open(two_seasons(), cx);
    let retry = |cx: &mut TestAppContext| {
        view.update(cx, |view, cx| view.retry(cx));
        cx.run_until_parked();
    };

    server.lock().unwrap().failing = vec!["/Seasons"];
    refresh(&view, cx);
    {
        let mut server = server.lock().unwrap();
        server.failing.clear();
        server.seasons[1] = ("s2", "Renamed");
    }
    retry(cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.seasons[view.selected].name, "Renamed");
        assert!(view.error.is_none());
    });

    server.lock().unwrap().failing = vec!["/Episodes"];
    view.update(cx, |view, cx| view.select_season(0, cx));
    cx.run_until_parked();
    server.lock().unwrap().failing.clear();
    retry(cx);
    assert_eq!(episodes(&view, cx), ["e1"]);
    view.read_with(cx, |view, _| assert_eq!(view.selected, 0));
}

#[gpui_kit::test]
fn a_change_to_the_play_target_in_another_season_concerns_the_page(cx: &mut TestAppContext) {
    let (view, _server) = open(two_seasons(), cx);
    view.update(cx, |view, cx| view.select_season(0, cx));
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert!(view.mentions(&["e2".into()])));
}

#[gpui_kit::test]
fn a_failed_lookup_is_said_and_retried_not_shown_as_missing(cx: &mut TestAppContext) {
    for failing in ["/Shows/NextUp", "/Items/show"] {
        let server = Server {
            failing: vec![failing],
            ..two_seasons()
        };
        let (view, server) = open(server, cx);
        // the lists are still usable
        assert!(!episodes(&view, cx).is_empty());
        view.read_with(cx, |view, _| assert!(view.failed(), "{failing}"));

        server.lock().unwrap().failing.clear();
        view.update(cx, |view, cx| view.retry(cx));
        cx.run_until_parked();
        view.read_with(cx, |view, _| {
            assert!(!view.failed(), "{failing}");
            assert!(view.next_up.is_some() && view.series.overview.is_some());
        });
    }
    // an answer with nothing next is not a failure
    let server = Server {
        next_up: None,
        ..two_seasons()
    };
    let (view, _server) = open(server, cx);
    view.read_with(cx, |view, _| assert!(!view.failed()));
}

#[gpui_kit::test]
fn a_watched_change_reloads_what_it_moves_whether_or_not_it_is_saved(cx: &mut TestAppContext) {
    let (view, server) = open(two_seasons(), cx);
    // how often episodes and Next Up are asked for while `id` is toggled
    let asked = |id: &str, kind: Toggle, cx: &mut TestAppContext| {
        server.lock().unwrap().asked.clear();
        view.update(cx, |view, cx| {
            let api = view.api.clone();
            toggle(view, &api, id, kind, cx)
        });
        cx.run_until_parked();
        let server = server.lock().unwrap();
        let count = |part: &str| server.asked.iter().filter(|p| p.contains(part)).count();
        (count("/Episodes"), count("/NextUp"))
    };

    for failing in [vec![], vec!["PlayedItems", "FavoriteItems"]] {
        server.lock().unwrap().failing = failing;
        assert_eq!(asked("show", Toggle::Played, cx), (1, 1));
        assert_eq!(asked("e2", Toggle::Played, cx), (0, 1));
        assert_eq!(asked("show", Toggle::Favorite, cx), (0, 0));
    }
}
