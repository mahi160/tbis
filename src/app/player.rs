//! Opening and leaving the Player for `AppView`.

use gpui_kit::component::Root;

use super::*;
use crate::design;
use crate::player::{Closed, PlayerView};

impl AppView {
    pub(super) fn open_player(&mut self, item: &Item, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        let (api, reports) = (main.api.clone(), main.reports.clone());
        // before the Player takes it
        main.player_return = window.focused(cx);
        let config = &self.config;
        let player = cx.new(|cx| PlayerView::new(api, reports, item, config, window, cx));
        let subscription =
            cx.subscribe_in(&player, window, |this, _, closed: &Closed, window, cx| {
                this.config.volume = closed.volume;
                this.config.muted = closed.muted;
                this.config.set_track_prefs(closed.track_prefs.clone());
                this.save_preferences("volume/track preferences");
                this.close_player(window, cx)
            });
        main.player = Some((player, subscription));
        set_video_background(true, window, cx);
        cx.notify();
    }

    fn close_player(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &mut self.screen else {
            return;
        };
        main.player = None; // drops mpv
        set_video_background(false, window, cx);
        main.refresh_after_leaving(cx);
        self.focus.focus(window, cx);
        if let Some(focus) = main.player_return.take() {
            focus.focus(window, cx);
        }
        cx.notify();
    }

    /// Server rejected the token: leave the Player (keeping its volume/tracks), then
    /// sign in again with the server prefilled. The reports the teardown queues are
    /// rejected too; this session's expiry receiver has had its one signal, so they
    /// can't sign out again.
    pub(super) fn session_expired(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Screen::Main(main) = &self.screen else {
            return;
        };
        let server = main.session.server.clone();
        if let Some((player, _)) = &main.player {
            player.update(cx, |player, cx| player.tear_down(cx));
            let closed = player.read(cx).remembered();
            self.config.volume = closed.volume;
            self.config.muted = closed.muted;
            self.config.set_track_prefs(closed.track_prefs);
            if window.is_fullscreen() {
                window.toggle_fullscreen();
            }
            set_video_background(false, window, cx);
        }
        self.log_out(window, cx);
        if let Screen::Login { view, .. } = &self.screen {
            view.update(cx, |login, cx| login.expired(&server, window, cx));
        }
    }
}

/// Player needs the window see-through so mpv's layer below gpui shows (ADR-0001).
fn set_video_background(video: bool, window: &mut Window, cx: &mut App) {
    window.set_background_appearance(if video {
        WindowBackgroundAppearance::Transparent
    } else {
        WindowBackgroundAppearance::Opaque
    });
    if let Some(Some(root)) = window.root::<Root>() {
        root.update(cx, |root, cx| {
            root.style().background = video.then(|| design::overlay::CLEAR.into());
            cx.notify();
        });
    }
}
