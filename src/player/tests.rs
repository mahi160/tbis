//! The Player's keys after the pointer and the menus have had a turn. A test window has
//! no surface to attach mpv to, so the Player runs here without video: a seek shows
//! only as its on-screen step.

// both globs below bring gpui's `test` attribute, which would shadow the built-in one
use core::prelude::v1::test;
use std::sync::Arc;

use gpui_kit::component::Root;
use gpui_kit::http_client::{AsyncBody, FakeHttpClient, HttpClient, Response};
use gpui_kit::*;

use super::*;
use crate::config::{AutoSkip, SeekSteps};
use crate::jellyfin::Session;
use crate::jellyfin::{Segment, SegmentKind};
use crate::mpv::{EndReason, FileEvent, MpvEvent, SubAdd};

fn config() -> Config {
    serde_json::from_value(serde_json::json!({ "device_id": "test", "session": null }))
        .expect("every other setting has a default")
}

fn api() -> Api {
    api_over(Arc::new(gpui_kit_native_http::ReqwestClient::new()))
}

fn api_over(http: Arc<dyn HttpClient>) -> Api {
    let (expired, _) = mpsc::unbounded();
    let session = Session {
        server: "http://127.0.0.1:1".into(),
        user_id: "user".into(),
        user_name: "test".into(),
        token: "test-token".into(),
    };
    Api::new(
        http,
        session,
        "http://127.0.0.1:1".into(),
        "device".into(),
        expired,
    )
}

fn open(cx: &mut TestAppContext) -> (Entity<PlayerView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(&config(), cx);
        bind_keys(cx);
        cx.set_global(SeekSteps::default());
        cx.set_global(AutoSkip::default());
    });
    let mut player = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| {
            let reports = Reporter::new(api(), cx);
            PlayerView::new(api(), reports, &Item::default(), &config(), window, cx)
        });
        player = Some(view.clone());
        Root::new(view, window, cx)
    });
    let player = player.expect("the window builds its view");
    player.update(cx, |this, cx| {
        // "Cannot start player" would cover the controls
        this.playback.error = None;
        this.playback.duration = 100.;
        cx.notify();
    });
    cx.run_until_parked();
    (player, cx)
}

/// The middle of the timeline, found as the pointer finds it: by its hover preview.
fn timeline_centre(player: &Entity<PlayerView>, cx: &mut VisualTestContext) -> Point<Pixels> {
    let window = cx.update(|window, _| window.viewport_size());
    let mut hovered = Vec::new();
    let mut y = window.height;
    while y > px(0.) {
        let at = point(window.width / 2., y);
        cx.simulate_mouse_move(at, None, Modifiers::default());
        if player.read_with(cx, |this, _| this.playback.hover_time.is_some()) {
            hovered.push(at);
        } else if !hovered.is_empty() {
            break;
        }
        y -= px(1.);
    }
    hovered[hovered.len() / 2]
}

fn surface_has_focus(player: &Entity<PlayerView>, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, cx| player.read(cx).focus.is_focused(window))
}

/// Clicks along the transport row, under the timeline and between `from` and `to` across
/// the window, until `done`.
fn click_the_transport_until(
    player: &Entity<PlayerView>,
    cx: &mut VisualTestContext,
    (from, to): (f32, f32),
    mut done: impl FnMut(&mut VisualTestContext) -> bool,
) {
    let timeline = timeline_centre(player, cx);
    let window = cx.update(|window, _| window.viewport_size());
    let mut y = timeline.y + px(12.);
    while y < window.height {
        let mut x = window.width * from;
        while x < window.width * to {
            cx.simulate_click(point(x, y), Modifiers::default());
            if done(cx) {
                return;
            }
            x += px(8.);
        }
        y += px(8.);
    }
    panic!("no click on the transport row did it");
}

/// The menus sit right of the middle.
fn open_a_menu(player: &Entity<PlayerView>, cx: &mut VisualTestContext) {
    click_the_transport_until(player, cx, (0.5, 1.), |cx| {
        player.read_with(cx, |this, _| this.menu_open)
    });
}

/// The on-screen step left by pressing Right, which only a seek shows.
fn step_after_right(player: &Entity<PlayerView>, cx: &mut VisualTestContext) -> Option<String> {
    player.update(cx, |this, _| this.hud = None);
    cx.simulate_keystrokes("right");
    player.read_with(cx, |this, _| this.hud.as_ref().map(ToString::to_string))
}

#[gpui_kit::test]
fn the_player_keeps_its_keys_after_the_timeline_is_clicked(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    let timeline = timeline_centre(&player, cx);

    cx.simulate_click(timeline, Modifiers::default());

    let position = player.read_with(cx, |this, cx| this.seek.read(cx).value().end());
    assert!(position > 0.3, "the click missed the timeline: {position}");
    assert!(surface_has_focus(&player, cx));
}

#[gpui_kit::test]
fn the_player_keeps_its_keys_after_the_volume_is_clicked(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    // unfolded, as it is under the pointer
    player.update(cx, |this, cx| {
        this.volume_hud = true;
        cx.notify();
    });
    cx.run_until_parked();
    let volume = |cx: &mut VisualTestContext| {
        player.read_with(cx, |this, cx| this.volume_slider.read(cx).value().end())
    };
    let before = volume(cx);

    click_the_transport_until(&player, cx, (0., 0.5), |cx| volume(cx) != before);

    assert!(surface_has_focus(&player, cx));
}

#[gpui_kit::test]
fn left_and_right_stay_in_an_open_menu(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    open_a_menu(&player, cx);

    assert_eq!(step_after_right(&player, cx), None);

    cx.simulate_keystrokes("escape");
    assert!(!player.read_with(cx, |this, _| this.menu_open));
    assert_eq!(step_after_right(&player, cx).as_deref(), Some("+10 s"));
}

#[gpui_kit::test]
fn a_menu_that_goes_away_unannounced_leaves_the_keys_and_the_hiding(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    open_a_menu(&player, cx);
    // the controls give way, as on an Episode change, and take the menu's button along
    player.update(cx, |this, cx| {
        this.playback.error = Some(PlayerError {
            title: START_FAILED,
            detail: "gone".into(),
        });
        cx.notify();
    });
    cx.run_until_parked();
    player.update_in(cx, |this, window, cx| {
        this.playback.error = None;
        this.refocus(window, cx);
    });
    cx.run_until_parked();
    assert!(
        player.read_with(cx, |this, _| this.menu_open),
        "the menu reported closing, so this no longer covers a stale flag"
    );

    assert_eq!(step_after_right(&player, cx).as_deref(), Some("+10 s"));
    cx.executor().advance_clock(HIDE_CONTROLS_AFTER);
    cx.run_until_parked();
    assert!(!player.read_with(cx, |this, _| this.controls_visible));
}

#[gpui_kit::test]
fn a_reload_keeps_what_the_viewer_decided_about_the_item(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    player.update(cx, |this, cx| {
        // Up next cancelled, and an intro already skipped that the viewer may sit through
        this.playback.about.next_cancelled = true;
        this.playback.about.auto_skipped = Some(12.);
        // as after a quality change, Auto's step down, or Retry
        this.reload_current(cx);

        assert!(this.playback.about.next_cancelled);
        assert_eq!(this.playback.about.auto_skipped, Some(12.));
    });
}

#[gpui_kit::test]
fn auto_skipped_credits_offer_the_next_episode_rather_than_jumping(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    // position reports, as mpv sends them, for a file of 100 s
    let at = |seconds: f64, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            player.update(cx, |this, cx| {
                let event = MpvEvent::File {
                    load: 1,
                    event: FileEvent::TimePos(seconds),
                };
                this.on_mpv(event, window, cx);
            });
        });
    };
    let credits = |start| Segment {
        kind: SegmentKind::Outro,
        start,
        end: 100.,
    };
    let arrive = |start: f64, cx: &mut VisualTestContext| {
        player.update(cx, |this, _| {
            let item = serde_json::from_value(serde_json::json!({"Id": "e1"})).unwrap();
            this.playback.item = Some(Arc::new(item));
            this.playback.load = Some(1);
            this.playback.finished = false;
            this.playback.about.segments = vec![credits(start)];
            this.playback.about.next = Some(Item::default());
            this.playback.about.next_cancelled = false;
            this.playback.about.credits_offer = None;
            this.playback.about.auto_skipped = None;
        });
        at(start, cx);
    };
    let state = |cx: &mut VisualTestContext| {
        player.read_with(cx, |this, _| {
            (this.time_overlays().up_next_left, this.playback.finished)
        })
    };

    // 45 s before the end: 30 s to decide, then on
    arrive(55., cx);
    assert_eq!(state(cx), (Some(30), false));
    at(70., cx);
    assert_eq!(state(cx), (Some(15), false));
    at(85., cx);
    assert!(state(cx).1, "the offer ran out");

    // cancelled: the credits play, and nothing follows
    arrive(55., cx);
    player.update(cx, |this, _| this.playback.about.next_cancelled = true);
    at(85., cx);
    assert_eq!(state(cx), (None, false));

    // sought past the offer, or back before it
    arrive(55., cx);
    for seconds in [95., 20.] {
        at(seconds, cx);
        assert!(!state(cx).1, "{seconds}");
    }
    assert_eq!(state(cx), (None, false));

    // late credits run into the end of the file, which takes it from there
    arrive(90., cx);
    assert_eq!(state(cx), (Some(10), false));
    at(100., cx);
    assert!(!state(cx).1);
}

/// A window that never draws its Player, as a minimized one doesn't.
struct Undrawn;

impl Render for Undrawn {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        Empty
    }
}

#[gpui_kit::test]
fn sleep_is_held_off_only_while_playing_though_nothing_is_drawn(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        crate::theme::init(&config(), cx);
        cx.set_global(SeekSteps::default());
        cx.set_global(AutoSkip::default());
    });
    let mut player = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        player = Some(cx.new(|cx| {
            let reports = Reporter::new(api(), cx);
            PlayerView::new(api(), reports, &Item::default(), &config(), window, cx)
        }));
        Undrawn
    });
    let player = player.expect("the window builds its view");

    let mut held_off = |started: bool, paused: bool| {
        player.update(cx, |this, cx| {
            this.playback.error = None;
            (this.playback.started, this.paused) = (started, paused);
            cx.notify();
        });
        cx.run_until_parked();
        player.read_with(cx, |this, _| this.awake.is_some())
    };
    assert!(held_off(true, false));
    assert!(!held_off(true, true));
    assert!(held_off(true, false));
    // still loading
    assert!(!held_off(false, false));
}

#[gpui_kit::test]
fn the_next_episode_stays_on_offer_while_the_video_is_in_pip(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    cx.update(|window, cx| {
        let elsewhere = window.window_handle();
        player.update(cx, |this, _| {
            this.playback.duration = 100.;
            this.playback.time = 80.;
            this.playback.about.next = Some(Item::default());
            // any window: only that the video is in PiP matters here
            this.pip = Some(elsewhere);
            assert!(this.up_next().is_some(), "PiP can still cancel it");
        });
    });
}

#[gpui_kit::test]
fn a_stream_cut_short_of_the_items_runtime_is_not_watched(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    cx.update(|window, cx| {
        player.update(cx, |this, cx| {
            this.playback.load = Some(1);
            this.playback.about.source.run_time_ticks = Some(900_000_000);
            // with no length in the stream, mpv reports what arrived as the duration
            this.playback.duration = 33.;
            this.playback.time = 33.;
            for event in [FileEvent::ReadFailed, FileEvent::EndFile(EndReason::Eof)] {
                this.on_mpv(MpvEvent::File { load: 1, event }, window, cx);
            }
            assert!(!this.playback.finished);
            assert!(this.playback.error.is_some(), "Retry is offered");
            assert_eq!(this.playback.time, 33.);
        });
    });
}

#[gpui_kit::test]
fn buffering_stops_the_system_clock_without_pausing(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    cx.update(|window, cx| {
        player.update(cx, |this, cx| {
            this.playback.load = Some(1);
            let mut after = |event| {
                this.on_mpv(MpvEvent::File { load: 1, event }, window, cx);
                let info = this.now_playing_info();
                (info.rate, info.paused)
            };
            assert_eq!(after(FileEvent::CoreIdle(false)), (1., false));
            assert_eq!(after(FileEvent::CoreIdle(true)), (0., false));
            assert_eq!(after(FileEvent::CoreIdle(false)), (1., false));
            assert_eq!(after(FileEvent::Pause(true)), (0., true));
        });
    });
}

#[gpui_kit::test]
fn segments_and_neighbours_do_not_wait_for_each_other(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    for held in ["/MediaSegments", "/Episodes"] {
        let http = FakeHttpClient::create(move |request| {
            let path = request.uri().path().to_string();
            async move {
                if path.contains(held) {
                    futures::future::pending::<()>().await;
                }
                let body = if path.contains("/MediaSegments") {
                    r#"{"Items":[{"Type":"Intro","StartTicks":0,"EndTicks":100000000}]}"#
                } else {
                    r#"{"Items":[{"Id":"b","Name":"b"},{"Id":"c","Name":"c"}]}"#
                };
                Ok(Response::builder().body(AsyncBody::from(body.to_string()))?)
            }
        });
        let api = api_over(http);
        player.update(cx, |this, cx| {
            this.playback.about.segments.clear();
            this.playback.about.next = None;
            this.playback._load = cx.spawn(async move |this, cx| {
                let series = Some("s".into());
                PlayerView::look_up_extras(this, api, "b".into(), series, None, cx).await;
            });
        });
        cx.run_until_parked();
        player.read_with(cx, |this, _| {
            let next = this
                .playback
                .about
                .next
                .as_ref()
                .map(|item| item.id.as_str());
            let segments = this.playback.about.segments.len();
            match held {
                "/Episodes" => assert_eq!((next, segments), (None, 1)),
                _ => assert_eq!((next, segments), (Some("c"), 0)),
            }
        });
    }
}

#[gpui_kit::test]
fn only_the_current_fetchs_failure_drops_the_pick(cx: &mut TestAppContext) {
    let (player, cx) = open(cx);
    player.update(cx, |this, cx| {
        this.playback.fetching = Some((3, Task::ready(())));
        this.playback.fetch_request = 2;
        let failed = || Err("404".to_string());
        for other in [SubAdd::Sidecar, SubAdd::Fetched(1)] {
            this.subtitle_added(other, failed(), cx);
            assert!(this.playback.fetching.is_some(), "{other:?}");
        }
        this.subtitle_added(SubAdd::Fetched(2), failed(), cx);
        assert!(this.playback.fetching.is_none());
    });
}
