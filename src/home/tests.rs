//! Home as the keyboard sees it: which rows are up, in what order and what they hold,
//! read by walking them against a fake server.

// gpui's `test` attribute would shadow the built-in one
use core::prelude::v1::test;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

use gpui_kit::component::Root;
use gpui_kit::http_client::{AsyncBody, FakeHttpClient, Response};
use gpui_kit::*;
use serde_json::{Value, json};

use super::HomeView;
use crate::components::browse;
use crate::config::{Config, HideSpoilers, HomeLayout};
use crate::jellyfin::{Api, Session, UserData, UserDataChange};
use crate::nav::Nav;

/// What the fake server answers, changeable while a test runs.
#[derive(Default)]
struct Server {
    resume: Vec<Value>,
    next_up: Vec<Value>,
    movies: Vec<Value>,
    series: Vec<Value>,
    /// (id, name, its items)
    libraries: Vec<(String, String, Vec<Value>)>,
    /// Requests whose path holds one of these fail.
    failing: Vec<&'static str>,
    /// Every path asked for.
    asked: Vec<String>,
}

impl Server {
    fn answer(&mut self, path: &str) -> (u16, Value) {
        self.asked.push(path.to_string());
        if self.failing.iter().any(|part| path.contains(part)) {
            return (500, Value::Null);
        }
        let listing = |items: &[Value]| json!({ "Items": items });
        let library = |id: &str| self.libraries.iter().find(|(l, ..)| l == id);
        let body = if path.starts_with("/UserItems/Resume") {
            listing(&self.resume)
        } else if path.starts_with("/Shows/NextUp") {
            listing(&self.next_up)
        } else if path.starts_with("/UserViews") {
            let views: Vec<_> = (self.libraries.iter())
                .map(|(id, name, _)| json!({"Id": id, "Name": name, "CollectionType": "movies"}))
                .collect();
            listing(&views)
        } else if let Some((_, after)) = path.split_once("ParentId=") {
            listing(library(after.split('&').next().unwrap()).map_or(&[], |(.., items)| items))
        } else if path.contains("IncludeItemTypes=Movie") {
            listing(&self.movies)
        } else if path.contains("IncludeItemTypes=Series") {
            listing(&self.series)
        } else {
            // the hero's full details; its list items do
            return (404, Value::Null);
        };
        (200, body)
    }
}

fn movie(id: &str, position: u64) -> Value {
    json!({
        "Id": id, "Name": id, "Type": "Movie",
        "UserData": {"PlaybackPositionTicks": position},
    })
}

struct Home {
    view: Entity<HomeView>,
    server: Arc<Mutex<Server>>,
    /// The `Nav`s emitted so far, as `open:id` or `play:id`, `+played` when watched.
    navs: Rc<RefCell<Vec<String>>>,
}

fn open(
    layout: HomeLayout,
    server: Server,
    cx: &mut TestAppContext,
) -> (Home, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        let config: Config = serde_json::from_value(json!({"device_id": "test"})).unwrap();
        crate::theme::init(&config, cx);
        browse::bind_keys(cx);
        cx.set_global(HideSpoilers::default());
    });
    let server = Arc::new(Mutex::new(server));
    let handler = server.clone();
    let http = FakeHttpClient::create(move |request| {
        let path = request.uri().path_and_query().unwrap().to_string();
        let (status, body) = handler.lock().unwrap().answer(&path);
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
    let api = Api::new(
        http,
        session,
        "http://jellyfin.test".into(),
        "device".into(),
        expired,
    );
    let navs = Rc::new(RefCell::new(Vec::new()));
    let mut view = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let home = cx.new(|cx| HomeView::new(api, layout, cx));
        view = Some(home.clone());
        Root::new(home, window, cx)
    });
    let view = view.expect("the window builds its view");
    let seen = navs.clone();
    cx.update(|_, cx| {
        cx.subscribe(&view, move |_, nav: &Nav, _| {
            let (how, item) = match nav {
                Nav::Open(item) => ("open", item),
                Nav::Play(item) => ("play", item),
                _ => return,
            };
            let played = if item.user_data.played { "+played" } else { "" };
            seen.borrow_mut().push(format!("{how}:{}{played}", item.id));
        })
        .detach();
    });
    view.update(cx, |view, cx| view.refresh(cx));
    cx.run_until_parked();
    (Home { view, server, navs }, cx)
}

impl Home {
    /// Presses `key` and returns what it emitted.
    fn press(&self, key: &str, cx: &mut VisualTestContext) -> Option<String> {
        let before = self.navs.borrow().len();
        cx.simulate_keystrokes(key);
        cx.run_until_parked();
        self.navs.borrow().get(before).cloned()
    }

    /// Tabs until the keyboard is on a card, and returns what Enter opens there.
    fn first_card(&self, cx: &mut VisualTestContext) -> String {
        (0..40)
            .find_map(|_| {
                self.press("tab", cx);
                self.press("enter", cx)
            })
            .expect("a card can be reached by Tab")
    }

    /// The item the keyboard is on in each row, from the current one downwards.
    fn walk_down(&self, cx: &mut VisualTestContext) -> Vec<String> {
        let mut seen = vec![self.press("enter", cx).expect("the keyboard is on a card")];
        loop {
            self.press("down", cx);
            let next = self.press("enter", cx).expect("the keyboard is on a card");
            if seen.last() == Some(&next) {
                return seen;
            }
            seen.push(next);
        }
    }

    fn asked(&self, part: &str) -> usize {
        let server = self.server.lock().unwrap();
        server
            .asked
            .iter()
            .filter(|path| path.contains(part))
            .count()
    }
}

fn simple_server() -> Server {
    Server {
        resume: vec![movie("resumed", 5)],
        next_up: vec![movie("next-1", 0), movie("next-2", 0)],
        // what is resumed or started is left out of the Movies row
        movies: vec![movie("resumed", 0), movie("started", 9), movie("movie", 0)],
        series: vec![movie("series", 0)],
        libraries: vec![("lib".into(), "Films".into(), vec![movie("in-library", 0)])],
        ..Server::default()
    }
}

fn modern_server() -> Server {
    Server {
        libraries: vec![
            (
                "a".into(),
                "Films".into(),
                vec![movie("a-1", 0), movie("a-2", 0)],
            ),
            ("b".into(), "Shows".into(), vec![movie("b-1", 0)]),
        ],
        ..simple_server()
    }
}

#[gpui_kit::test]
fn the_simple_layout_shows_its_rows_in_order(cx: &mut TestAppContext) {
    let (home, cx) = open(HomeLayout::Simple, simple_server(), cx);
    assert_eq!(home.first_card(cx), "open:resumed");
    assert_eq!(
        home.walk_down(cx),
        ["open:resumed", "open:next-1", "open:movie", "open:series"]
    );
    assert_eq!(home.press("space", cx).as_deref(), Some("play:series"));
    assert_eq!(home.asked("/UserViews"), 0);
}

#[gpui_kit::test]
fn the_modern_layout_has_a_row_per_library_in_place_of_movies_and_series(cx: &mut TestAppContext) {
    let (home, cx) = open(HomeLayout::Modern, modern_server(), cx);
    // the hero comes first and has no card to open with Enter
    home.first_card(cx);
    for _ in 0..6 {
        home.press("up", cx);
    }
    let rows = home.walk_down(cx);
    assert_eq!(rows[rows.len() - 2..], ["open:a-1", "open:b-1"]);
    assert!(
        rows.iter()
            .all(|row| row != "open:movie" && row != "open:series"),
        "{rows:?}"
    );
    assert!(rows.contains(&"open:next-1".to_string()), "{rows:?}");
}

#[gpui_kit::test]
fn pushed_watch_state_reaches_the_cards(cx: &mut TestAppContext) {
    let (home, cx) = open(HomeLayout::Simple, simple_server(), cx);
    let change = UserDataChange {
        item_id: "resumed".into(),
        data: UserData {
            played: true,
            ..UserData::default()
        },
    };
    home.view
        .update(cx, |view, cx| view.apply_user_data(&[change], cx));
    assert_eq!(home.first_card(cx), "open:resumed+played");
}

#[gpui_kit::test]
fn a_reload_keeps_each_row_on_its_card(cx: &mut TestAppContext) {
    let (home, cx) = open(HomeLayout::Modern, modern_server(), cx);
    home.first_card(cx);
    for _ in 0..6 {
        home.press("down", cx);
    }
    // the last row is b's; go back up to a's and along it
    home.press("up", cx);
    home.press("right", cx);
    assert_eq!(home.press("enter", cx).as_deref(), Some("open:a-2"));

    // a Library appears ahead of them, and one is renamed
    {
        let mut server = home.server.lock().unwrap();
        server
            .libraries
            .insert(0, ("new".into(), "New".into(), vec![movie("new-1", 0)]));
        server.libraries[1].1 = "Cinema".into();
    }
    home.view.update(cx, |view, cx| view.refresh(cx));
    cx.run_until_parked();

    assert_eq!(home.press("enter", cx).as_deref(), Some("open:a-2"));
    assert_eq!(home.press("up", cx), None);
    assert_eq!(home.press("enter", cx).as_deref(), Some("open:new-1"));
}

#[gpui_kit::test]
fn a_library_that_goes_away_takes_its_row(cx: &mut TestAppContext) {
    let (home, cx) = open(HomeLayout::Modern, modern_server(), cx);
    home.server.lock().unwrap().libraries.pop();
    home.view.update(cx, |view, cx| view.refresh(cx));
    cx.run_until_parked();
    home.first_card(cx);
    let rows = home.walk_down(cx);
    assert_eq!(rows.last().map(String::as_str), Some("open:a-1"));
    assert!(!rows.contains(&"open:b-1".to_string()), "{rows:?}");
}

/// Presses every control Tab reaches until `part` has been asked for again.
fn retry(home: &Home, part: &str, cx: &mut VisualTestContext) {
    let before = home.asked(part);
    for _ in 0..60 {
        home.press("tab", cx);
        home.press("enter", cx);
        // a button clicks when the key comes back up
        let keystroke = Keystroke::parse("enter").unwrap();
        cx.simulate_event(KeyUpEvent { keystroke });
        cx.run_until_parked();
        if home.asked(part) > before {
            return;
        }
    }
    panic!("no Retry asked for {part} again");
}

#[gpui_kit::test]
fn retry_asks_again_only_for_what_failed(cx: &mut TestAppContext) {
    let server = Server {
        failing: vec!["/Shows/NextUp"],
        ..simple_server()
    };
    let (home, cx) = open(HomeLayout::Simple, server, cx);
    home.server.lock().unwrap().failing.clear();
    retry(&home, "/Shows/NextUp", cx);
    assert_eq!(home.asked("/Shows/NextUp"), 2);
    assert_eq!(home.asked("/UserItems/Resume"), 1);
    assert!(home.first_card(cx).starts_with("open:"));
}

#[gpui_kit::test]
fn retry_finds_the_libraries_after_their_lookup_failed(cx: &mut TestAppContext) {
    let server = Server {
        failing: vec!["/UserViews"],
        ..modern_server()
    };
    let (home, cx) = open(HomeLayout::Modern, server, cx);
    assert_eq!(home.asked("ParentId="), 0);
    home.server.lock().unwrap().failing.clear();
    retry(&home, "/UserViews", cx);
    assert_eq!(home.asked("/UserViews"), 2);
    assert_eq!(home.asked("ParentId="), 2);
}
