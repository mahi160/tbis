//! Applying and saving preferences for `AppView`.

use super::*;
use crate::config::Settings;
use crate::theme;

impl AppView {
    /// Puts a changed Settings into the running app and saves it: each effect only when
    /// its value changed.
    pub(super) fn apply_settings(&mut self, new: &Settings, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.config.settings, new.clone());
        new.set_globals(Some(&old), cx);
        if new.theme != old.theme || new.custom_theme != old.custom_theme {
            theme::apply(theme::active(new), new.custom_theme.as_deref(), cx);
        }
        if let Screen::Main(main) = &self.screen {
            if new.backdrops != old.backdrops {
                main.sync_backdrops(new.backdrops.0, cx);
            }
            if new.home_layout != old.home_layout {
                main.home
                    .update(cx, |view, cx| view.set_layout(new.home_layout, cx));
            }
            if new.library_grouping != old.library_grouping {
                for view in [&main.movies, &main.series] {
                    view.update(cx, |view, cx| view.set_grouping(new.library_grouping, cx));
                }
            }
        }
        self.save_preferences("settings");
    }

    /// Saves off the UI thread; `preferences_saved` hears how it went.
    pub(super) fn save_preferences(&self, what: &'static str) {
        self.writer.save(&self.config, what);
    }

    /// Says once that preferences aren't reaching disk, until a save works again.
    pub(super) fn preferences_saved(
        &mut self,
        result: config::Saved,
        window: &mut Window,
        cx: &mut App,
    ) {
        if result.is_ok() {
            self.preference_save_failed = false;
        } else if !self.preference_save_failed {
            self.preference_save_failed = true;
            window.push_notification(
                Notification::error("Couldn't save preferences. Changes may not survive restart."),
                cx,
            );
        }
    }
}
