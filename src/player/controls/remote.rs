//! Media keys and Now Playing.

use gpui_kit::*;

use crate::config::SeekSteps;
use crate::now_playing::{Info, NowPlaying, RemoteCommand};

use super::super::PlayerView;
#[cfg(not(target_os = "linux"))]
use super::super::{NextEpisode, PreviousEpisode};

impl PlayerView {
    #[cfg(target_os = "linux")]
    pub(in crate::player) fn on_remote(
        &mut self,
        command: RemoteCommand,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        match command {}
    }

    #[cfg(not(target_os = "linux"))]
    pub(in crate::player) fn on_remote(
        &mut self,
        command: RemoteCommand,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match command {
            RemoteCommand::Play | RemoteCommand::Pause => {
                self.with_mpv("set_pause", |mpv| {
                    mpv.set_pause(matches!(command, RemoteCommand::Pause))
                });
            }
            RemoteCommand::Toggle => self.pause_toggle(window, cx),
            RemoteCommand::SkipForward => self.seek_step(true, false, window, cx),
            RemoteCommand::SkipBackward => self.seek_step(false, false, window, cx),
            RemoteCommand::Seek(seconds) => {
                self.with_mpv("seek", |mpv| mpv.seek(seconds));
            }
            RemoteCommand::Previous => self.previous_episode(&PreviousEpisode, window, cx),
            RemoteCommand::Next => self.next_episode(&NextEpisode, window, cx),
        }
    }

    /// Creates, updates and drops Now Playing to match the Player; called on every
    /// notification and time update.
    pub(in crate::player) fn sync_now_playing(&mut self, window: &Window, cx: &App) {
        let wanted = self.playback.item.is_some() && self.playback.error.is_none();
        if !wanted {
            self.now_playing = None;
        } else if self.now_playing.is_none() {
            let step = f64::from(cx.global::<SeekSteps>().short);
            let now_playing = NowPlaying::new(window, self.remote.clone(), step);
            if let Some(bytes) = &self.playback.about.artwork {
                now_playing.set_artwork(bytes);
            }
            self.now_playing = Some(now_playing);
        }
        let Some(now_playing) = &mut self.now_playing else {
            return;
        };
        now_playing.set_episode_nav(
            self.playback.about.previous.is_some(),
            self.playback.about.next.is_some(),
        );
        let info = self.now_playing_info();
        if let Some(now_playing) = &mut self.now_playing {
            now_playing.update(&info);
        }
    }

    /// What the system should show for the item that is playing.
    pub(in crate::player) fn now_playing_info(&self) -> Info {
        // Episode: "S01E06 · Name" over the Series title; Movie: its name alone
        let (title, subtitle) = match &self.playback.about.subtitle {
            Some(episode) => (
                episode.to_string(),
                Some(self.playback.about.title.to_string()),
            ),
            None => (self.playback.about.title.to_string(), None),
        };
        // buffering and seeking hold the position too, without being a pause
        let held = self.paused || self.core_idle;
        Info {
            title,
            subtitle,
            duration: self.playback.duration,
            elapsed: self.playback.time,
            rate: if held { 0. } else { self.speed },
            paused: self.paused,
        }
    }
}
