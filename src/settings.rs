//! Settings screen: opened from the title-bar user menu as a detail page. One
//! `SettingPage` per area; add a setting by adding a `SettingItem` to a group.

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::{IconName, v_flex};
use gpui_kit::*;

use crate::components::button::icon_button;
use crate::components::layout::{grow, page_header};
use crate::components::settings::{SettingField, SettingGroup, SettingItem, SettingPage, settings};
use crate::config::{
    AutoSkip, BITRATE_CAPS, Config, HideSpoilers, HomeLayout, LibraryGrouping, SeekSteps, Settings,
    ShowBackdrops, SubtitleStyle, VideoQuality,
};
use crate::language;
use crate::mpv;
use crate::nav::Nav;
use crate::shaders::ShaderProfile;
use crate::theme;
use crate::theme_editor::ThemeEditor;

const NO_PREFERENCE: &str = "";
/// Pause in typing before mpv.conf is written.
const MPV_CONF_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(500);
const OFF: &str = "off";

impl Settings {
    /// Publishes the preferences running views read as globals; given what was in force
    /// before, only those that changed.
    pub fn set_globals(&self, old: Option<&Self>, cx: &mut App) {
        if old.is_none_or(|old| old.seek != self.seek) {
            cx.set_global(self.seek);
        }
        if old.is_none_or(|old| old.hide_spoilers != self.hide_spoilers) {
            cx.set_global(self.hide_spoilers);
        }
        if old.is_none_or(|old| old.auto_skip != self.auto_skip) {
            cx.set_global(self.auto_skip);
        }
    }
}

/// A setting changed; the app saves it.
pub struct SettingsChanged(pub Settings);

/// One device-wide draft, owned by the app rather than any Settings page.
pub(crate) struct MpvConfigDraft {
    /// The user's mpv.conf.
    path: std::path::PathBuf,
    editor: Option<WeakEntity<TextareaState>>,
    _edit: Option<Subscription>,
    // Keep the editor (including its latest text) alive even after navigation.
    pending: Option<Entity<TextareaState>>,
    /// The file's text the edits started from; a save replaces nothing else.
    base: String,
    /// What the file held when a save was refused for having changed.
    changed: Option<String>,
    error: Option<SharedString>,
    // Replacing the previous task restarts the debounce.
    _write: Option<Task<()>>,
}

impl Default for MpvConfigDraft {
    fn default() -> Self {
        Self::at(mpv::user_config_path())
    }
}

impl MpvConfigDraft {
    fn at(path: std::path::PathBuf) -> Self {
        Self {
            path,
            editor: None,
            _edit: None,
            pending: None,
            base: String::new(),
            changed: None,
            error: None,
            _write: None,
        }
    }

    fn editor(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Entity<TextareaState>, SharedString> {
        // Only unsaved edits outrank the file.
        if let Some(editor) = &self.pending {
            return Ok(editor.clone());
        }
        let text = mpv::user_config(&self.path).map_err(|err| {
            // an editor still alive must not save over a file that can't be read
            self.editor = None;
            self._edit = None;
            crate::log::write(&format!("reading mpv.conf failed: {err}"));
            SharedString::from(format!(
                "Couldn't read {}: {err}. The file is left unchanged. Fix its \
                 permissions or save it as UTF-8 text, then reopen Settings.",
                self.path.display()
            ))
        })?;
        self.base = text.clone();
        // gpui can keep a focused editor alive after its page closed: refresh it
        if let Some(editor) = self.editor.as_ref().and_then(WeakEntity::upgrade) {
            editor.update(cx, |editor, cx| editor.set_value(text, window, cx));
            return Ok(editor);
        }
        let editor = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(6, 20)
                .default_value(text)
        });
        self.editor = Some(editor.downgrade());
        let edit = cx.subscribe(&editor, |draft, editor, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                draft.pending = Some(editor);
                draft._write = Some(cx.spawn(async |draft, cx| {
                    cx.background_executor().timer(MPV_CONF_DEBOUNCE).await;
                    draft.update(cx, Self::flush).ok();
                }));
            }
        });
        self._edit = Some(edit);
        Ok(editor)
    }

    pub(crate) fn error(&self) -> Option<SharedString> {
        self.error.clone()
    }

    pub(crate) fn flush(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(editor) = &self.pending else {
            return true;
        };
        // Read, save and acknowledge in one foreground update. A timer never owns
        // a snapshot that could overwrite or acknowledge newer text.
        let text = editor.read(cx).value().to_string();
        match mpv::save_user_config(self.path.clone(), &text, &self.base) {
            Ok(()) => {
                self.base = if text.trim().is_empty() {
                    String::new()
                } else {
                    text
                };
                self.clear_pending(cx);
            }
            Err(err) => {
                // the file's text stays out of the log: it can hold credentials
                let message = match err {
                    mpv::SaveError::Changed(current) => {
                        crate::log::write("saving mpv.conf refused: changed outside tbis");
                        self.changed = Some(current);
                        "mpv.conf was changed outside tbis, so your edits weren't saved. Keep \
                         file copies your edits to the clipboard and drops them."
                            .into()
                    }
                    mpv::SaveError::Io(err) => {
                        crate::log::write(&format!("saving mpv.conf failed: {err}"));
                        format!(
                            "Couldn't save mpv.conf ({}). Your edits are still available in Settings.",
                            err.kind()
                        )
                    }
                };
                self.error = Some(message.into());
                cx.notify();
            }
        }
        self.pending.is_none()
    }

    /// Whether the last save was refused for an outside change.
    pub(crate) fn conflicted(&self) -> bool {
        self.changed.is_some()
    }

    /// Saves again, at the user's request. Never over an outside change.
    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        self.flush(cx);
    }

    /// Saves the edits over the outside change the user was told of; one made since is
    /// refused like the first.
    pub(crate) fn replace(&mut self, cx: &mut Context<Self>) {
        if let Some(current) = self.changed.take() {
            self.base = current;
        }
        self.flush(cx);
    }

    /// Drops the edits for what the file holds now, leaving them on the clipboard.
    pub(crate) fn keep_file(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(editor) = self.pending.take() {
            let edits = editor.read(cx).value().to_string();
            cx.write_to_clipboard(ClipboardItem::new_string(edits));
            self._write = None;
            // an open Settings page shows the file again
            if let Err(err) = self.editor(window, cx) {
                crate::log::write(&format!("reloading mpv.conf failed: {err}"));
            }
        }
        self.clear_pending(cx);
    }

    pub(crate) fn clear_pending(&mut self, cx: &mut Context<Self>) {
        self.pending = None;
        self.changed = None;
        self.error = None;
        cx.notify();
    }
}

pub struct SettingsView {
    settings: Entity<Settings>,
    /// The mpv.conf editor, or why the file can't be read; then nothing writes it.
    mpv_conf: Result<Entity<TextareaState>, SharedString>,
    /// Reset was clicked once; a second click within a few seconds resets.
    confirm_reset: bool,
    _confirm_reset: Task<()>,
    _observe: Subscription,
}

impl EventEmitter<Nav> for SettingsView {}
impl EventEmitter<SettingsChanged> for SettingsView {}

impl SettingsView {
    pub(crate) fn new(
        config: &Config,
        draft: &Entity<MpvConfigDraft>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = cx.new(|_| config.settings.clone());
        let mpv_conf = draft.update(cx, |draft, cx| draft.editor(window, cx));
        // the app applies what changed; this page only edits
        let _observe = cx.observe(&settings, |_, settings, cx| {
            let mut new = settings.read(cx).clone();
            let shown = theme::active(&new);
            if new.theme.as_deref().is_some_and(|theme| theme != shown) {
                // e.g. Custom whose JSON no longer parses: name the theme showing
                crate::log::write(&format!("theme {:?} shown as {shown:?}", new.theme));
                new.theme = Some(shown.into());
                settings.update(cx, |settings, _| settings.theme = Some(shown.into()));
            }
            cx.notify();
            cx.emit(SettingsChanged(new));
        });
        Self {
            settings,
            mpv_conf,
            confirm_reset: false,
            _confirm_reset: Task::ready(()),
            _observe,
        }
    }

    /// Seconds dropdown over one `SeekSteps` field.
    fn seek_item(
        &self,
        title: &'static str,
        choices: &[u32],
        field: fn(&mut SeekSteps) -> &mut u32,
    ) -> SettingItem {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        SettingItem::new(
            title,
            SettingField::dropdown(
                choices
                    .iter()
                    .map(|s| (s.to_string().into(), format!("{s} s").into()))
                    .collect(),
                move |cx| field(&mut read.read(cx).seek.clone()).to_string().into(),
                move |value, cx| {
                    write.update(cx, |steps, cx| {
                        if let Ok(seconds) = value.parse() {
                            *field(&mut steps.seek) = seconds;
                            cx.notify();
                        }
                    })
                },
            ),
        )
    }

    /// Dropdown over one setting with a fixed set of `choices`, shown and picked by label.
    fn choice_item<T: Copy + Default + 'static>(
        &self,
        title: &'static str,
        choices: &'static [T],
        label: fn(T) -> &'static str,
        get: fn(&Settings) -> T,
        set: fn(&mut Settings, T),
    ) -> SettingItem {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        SettingItem::new(
            title,
            SettingField::dropdown(
                choices
                    .iter()
                    .map(|c| (SharedString::from(label(*c)), SharedString::from(label(*c))))
                    .collect(),
                move |cx| label(get(read.read(cx))).into(),
                move |value, cx| {
                    write.update(cx, |settings, cx| {
                        let picked = choices
                            .iter()
                            .copied()
                            .find(|c| label(*c) == value.as_ref())
                            .unwrap_or_default();
                        set(settings, picked);
                        cx.notify();
                    })
                },
            ),
        )
    }

    /// Switch over one on/off setting.
    fn toggle_item(
        &self,
        title: &'static str,
        get: fn(&Settings) -> bool,
        set: fn(&mut Settings, bool),
    ) -> SettingItem {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        SettingItem::new(
            title,
            SettingField::switch(
                move |cx| get(read.read(cx)),
                move |on, cx| {
                    write.update(cx, |settings, cx| {
                        set(settings, on);
                        cx.notify();
                    })
                },
            ),
        )
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        self.settings.update(cx, |settings, cx| {
            *settings = Settings {
                custom_theme: settings.custom_theme.take(),
                ..Settings::default()
            };
            cx.notify();
        });
    }

    /// First click arms the reset for a few seconds; a second click within them resets.
    fn reset_clicked(&mut self, cx: &mut Context<Self>) {
        if self.confirm_reset {
            self.confirm_reset = false;
            self._confirm_reset = Task::ready(());
            self.reset(cx);
        } else {
            self.confirm_reset = true;
            self._confirm_reset = cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(4))
                    .await;
                this.update(cx, |this, cx| {
                    this.confirm_reset = false;
                    cx.notify();
                })
                .ok();
            });
        }
        cx.notify();
    }

    fn general_page(&self, cx: &Context<Self>) -> SettingPage {
        let label = if self.confirm_reset {
            "Click again to reset"
        } else {
            "Reset"
        };
        let view = cx.entity().downgrade();
        let reset = SettingItem::new(
            "Reset all settings",
            SettingField::action(label, move |_, cx| {
                view.update(cx, |this, cx| this.reset_clicked(cx)).ok();
            }),
        )
        .description(
            "Restores everything on these pages. Your sign-in, window size, mpv.conf and \
             custom theme are kept.",
        );
        SettingPage::new("General").group(SettingGroup::new().items([reset]))
    }

    fn seek_group(&self) -> SettingGroup {
        let auto_skip = self
            .toggle_item(
                "Skip intros and credits automatically",
                |s| s.auto_skip.0,
                |s, on| s.auto_skip = AutoSkip(on),
            )
            .description("Seeking back into a skipped intro plays it.");
        SettingGroup::new().title("Seeking").items([
            auto_skip,
            self.seek_item("Short seek (\u{2190} \u{2192})", &[5, 10, 15, 30], |s| {
                &mut s.short
            })
            .description("Also used by media keys and Control Center."),
            self.seek_item(
                "Long seek (\u{2325}\u{2190} \u{2325}\u{2192})",
                &[30, 60, 120, 300],
                |s| &mut s.long,
            ),
        ])
    }

    fn appearance_page(&self) -> SettingPage {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        let theme = SettingItem::new(
            "Theme",
            SettingField::dropdown(
                theme::NAMES
                    .into_iter()
                    .chain([theme::CUSTOM])
                    .map(|n| (SharedString::from(n), SharedString::from(n)))
                    .collect(),
                move |cx| theme::active(read.read(cx)).into(),
                move |value, cx| {
                    write.update(cx, |settings, cx| {
                        // first pick of Custom starts from the theme in use
                        if value == theme::CUSTOM && settings.custom_theme.is_none() {
                            let in_use = theme::active(settings);
                            settings.custom_theme = Some(theme::export(in_use, None));
                        }
                        settings.theme = Some(value.to_string());
                        cx.notify();
                    })
                },
            ),
        );
        let settings = self.settings.clone();
        let custom = SettingItem::new(
            "Custom theme",
            SettingField::action("Edit…", move |window, cx| {
                ThemeEditor::open(settings.clone(), window, cx)
            }),
        )
        .description("Paste or import a theme, or copy it as JSON to share it.");
        let spoilers = self
            .toggle_item(
                "Hide episode spoilers",
                |s| s.hide_spoilers.0,
                |s, hide| s.hide_spoilers = HideSpoilers(hide),
            )
            .description(
                "Blur the images and hide the descriptions of episodes you haven't watched.",
            );
        let backdrops = self
            .toggle_item(
                "Backdrops",
                |s| s.backdrops.0,
                |s, show| s.backdrops = ShowBackdrops(show),
            )
            .description(
                "Show a dimmed backdrop from your library behind Home, Movies and Series.",
            );
        let layout = self
            .choice_item(
                "Layout",
                &HomeLayout::ALL,
                HomeLayout::label,
                |s| s.home_layout,
                |s, layout| s.home_layout = layout,
            )
            .description(
                "Modern puts a featured item on top of Home, then a row for each Library.",
            );
        let grouping = self
            .choice_item(
                "Libraries",
                &LibraryGrouping::ALL,
                LibraryGrouping::label,
                |s| s.library_grouping,
                |s, grouping| s.library_grouping = grouping,
            )
            .description("Separate adds a tab for each Library on Movies and Series.");
        SettingPage::new("Appearance").group(
            SettingGroup::new().items([theme, custom, layout, grouping, backdrops, spoilers]),
        )
    }

    fn video_group(&self) -> SettingGroup {
        let quality = self
            .choice_item(
                "Quality",
                &VideoQuality::ALL,
                VideoQuality::label,
                |s| s.video_quality,
                |s, quality| s.video_quality = quality,
            )
            .description(
                "Fast saves power; High looks best on a capable GPU. Applies to the next video.",
            );
        let upscaling = self
            .choice_item(
                "Upscaling",
                &ShaderProfile::ALL,
                ShaderProfile::label,
                |s| s.shaders,
                |s, profile| s.shaders = profile,
            )
            .description(
                "Anime4K sharpens and upscales animation; not meant for live action. \
                 Quality needs a strong GPU. Press U in the Player to cycle.",
            );
        SettingGroup::new()
            .title("Video")
            .items([quality, upscaling])
    }

    fn mpv_group(&self) -> SettingGroup {
        let conf = match &self.mpv_conf {
            Ok(state) => SettingItem::new("mpv.conf", SettingField::code(state.clone()))
                .description(
                    "Any mpv option, one per line, such as deband=yes or \
                     tone-mapping=hable. Overrides the settings above.",
                ),
            Err(why) => SettingItem::new("mpv.conf", SettingField::Note).description(why.clone()),
        };
        SettingGroup::new()
            .title("mpv")
            .description("Applies from the next playback.")
            .items([conf])
    }

    fn audio_group(&self) -> SettingGroup {
        let passthrough = self
            .toggle_item(
                "Bitstream passthrough",
                |s| s.audio.passthrough,
                |s, on| s.audio.passthrough = on,
            )
            .description(
                "Send AC3/DTS/E-AC3 straight to an AV receiver instead of decoding it here.",
            );
        let loudness = self
            .toggle_item(
                "Loudness normalization",
                |s| s.audio.loudness_norm,
                |s, on| s.audio.loudness_norm = on,
            )
            .description("Evens out quiet dialogue and loud effects (\"night mode\").");
        SettingGroup::new()
            .title("Audio")
            .description("Applies from the next playback.")
            .items([passthrough, loudness])
    }

    fn streaming_group(&self) -> SettingGroup {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        let cap = SettingItem::new(
            "Maximum bitrate",
            SettingField::dropdown(
                BITRATE_CAPS
                    .iter()
                    .map(|(cap, label)| {
                        let value = Option::from(*cap)
                            .map(|m: u32| m.to_string())
                            .unwrap_or_default();
                        (SharedString::from(value), SharedString::from(*label))
                    })
                    .collect(),
                move |cx| {
                    Option::<u32>::from(read.read(cx).max_bitrate_mbps)
                        .map(|m| m.to_string())
                        .unwrap_or_default()
                        .into()
                },
                move |value, cx| {
                    write.update(cx, |cap, cx| {
                        cap.max_bitrate_mbps = value.parse::<u32>().ok().into();
                        cx.notify();
                    })
                },
            ),
        )
        .description(
            "Files above the limit are transcoded by the server; Original plays the file \
             itself, and Auto picks the limit your connection keeps up with. Applies from \
             the next playback; the Player can change it per session.",
        );
        SettingGroup::new().title("Streaming").items([cap])
    }

    /// Dropdown over `SubtitleStyle` field: `options` as (value, label), with
    /// `get`/`set` mapping the field to and from the option value.
    fn subtitle_item(
        &self,
        title: &'static str,
        options: &[(&str, &str)],
        get: fn(&SubtitleStyle) -> String,
        set: fn(&mut SubtitleStyle, &str),
    ) -> SettingItem {
        let (read, write) = (self.settings.clone(), self.settings.clone());
        SettingItem::new(
            title,
            SettingField::dropdown(
                options
                    .iter()
                    .map(|(v, l)| {
                        (
                            SharedString::from(v.to_string()),
                            SharedString::from(l.to_string()),
                        )
                    })
                    .collect(),
                move |cx| get(&read.read(cx).subtitles).into(),
                move |value, cx| {
                    write.update(cx, |style, cx| {
                        set(&mut style.subtitles, &value);
                        cx.notify();
                    })
                },
            ),
        )
    }

    fn subtitles_group(&self) -> SettingGroup {
        SettingGroup::new()
            .title("Subtitles")
            .description("Text subtitles only; image subtitles keep their own look. Applies from the next playback.")
            .items([
                self.subtitle_item(
                    "Size",
                    &[("75", "Small"), ("100", "Default"), ("125", "Large"), ("150", "Larger"), ("200", "Huge")],
                    |s| s.scale.to_string(),
                    |s, v| s.scale = v.parse().unwrap_or(100),
                ),
                self.subtitle_item(
                    "Colour",
                    &[("#FFFFFF", "White"), ("#FFE66D", "Yellow"), ("#D8D8D8", "Soft grey"), ("#7FDBFF", "Cyan")],
                    |s| s.color.clone(),
                    |s, v| s.color = v.to_string(),
                ),
                self.subtitle_item(
                    "Position",
                    &[("100", "Bottom"), ("95", "Slightly raised"), ("88", "Raised")],
                    |s| s.position.to_string(),
                    |s, v| s.position = v.parse().unwrap_or(100),
                ),
                self.subtitle_item(
                    "Style",
                    &[("outline", "Outline"), ("box", "Dark box")],
                    |s| if s.background { "box" } else { "outline" }.into(),
                    |s, v| s.background = v == "box",
                ),
            ])
    }

    fn language_options(
        extra: &[(&'static str, &'static str)],
    ) -> Vec<(SharedString, SharedString)> {
        extra
            .iter()
            .map(|(value, label)| (SharedString::from(*value), SharedString::from(*label)))
            .chain(language::LANGUAGES.iter().filter_map(|(code, label, _)| {
                Some((SharedString::from(*code), SharedString::from((*label)?)))
            }))
            .collect()
    }

    fn playback_page(&self) -> SettingPage {
        let (audio_get, audio_set) = (self.settings.clone(), self.settings.clone());
        let audio = SettingItem::new(
            "Audio language",
            SettingField::dropdown(
                Self::language_options(&[(NO_PREFERENCE, "No preference")]),
                move |cx| {
                    audio_get
                        .read(cx)
                        .language
                        .audio_lang
                        .clone()
                        .unwrap_or_default()
                        .into()
                },
                move |value, cx| {
                    audio_set.update(cx, |pref, cx| {
                        pref.language.audio_lang = (!value.is_empty()).then(|| value.to_string());
                        cx.notify();
                    })
                },
            ),
        )
        .description("Used when an item has no remembered audio track.");

        let (subs_get, subs_set) = (self.settings.clone(), self.settings.clone());
        let subtitles = SettingItem::new(
            "Subtitle language",
            SettingField::dropdown(
                Self::language_options(&[(NO_PREFERENCE, "No preference"), (OFF, "Off")]),
                move |cx| {
                    let pref = &subs_get.read(cx).language;
                    match (pref.subtitles_enabled, &pref.subtitle_lang) {
                        (Some(false), _) => OFF.into(),
                        (Some(true), Some(lang)) => lang.clone().into(),
                        _ => NO_PREFERENCE.into(),
                    }
                },
                move |value, cx| {
                    subs_set.update(cx, |pref, cx| {
                        (pref.language.subtitles_enabled, pref.language.subtitle_lang) =
                            match value.as_ref() {
                                NO_PREFERENCE => (None, None),
                                OFF => (Some(false), None),
                                lang => (Some(true), Some(lang.to_string())),
                            };
                        cx.notify();
                    })
                },
            ),
        )
        .description("Used when an item has no remembered subtitle track.");

        SettingPage::new("Playback").groups([
            SettingGroup::new()
                .title("Language")
                .items([audio, subtitles]),
            self.subtitles_group(),
            self.seek_group(),
            self.video_group(),
            self.audio_group(),
            self.streaming_group(),
            self.mpv_group(),
        ])
    }
}

impl Render for SettingsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .child(page_header(
                Some(
                    icon_button("settings-back", IconName::ArrowLeft, "Back", cx)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(Nav::Back))),
                ),
                "Settings",
            ))
            .child(grow().child(settings("settings").pages([
                self.playback_page(),
                self.appearance_page(),
                self.general_page(cx),
            ])))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::Root;
    use gpui_kit::component::input::TextareaState;
    use gpui_kit::{AppContext as _, Entity, TestAppContext, VisualTestContext};

    use super::MpvConfigDraft;
    use crate::config::{Config, Settings};
    use crate::theme;
    use serde_json::{Value, json};

    fn type_into(editor: &Entity<TextareaState>, text: &str, cx: &mut VisualTestContext) {
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                editor.set_value(text.to_string(), window, cx);
                cx.emit(gpui_kit::component::input::InputEvent::Change);
            });
        });
    }

    #[gpui_kit::test]
    fn an_outside_change_is_replaced_only_when_asked(cx: &mut TestAppContext) {
        let dir = std::env::temp_dir().join(format!("tbis-draft-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("mpv.conf");
        std::fs::write(&path, "mine=1").unwrap();
        let file = || std::fs::read_to_string(&path).unwrap();
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&crate::config::unloadable(), cx);
        });
        let draft = cx.new(|_| MpvConfigDraft::at(path.clone()));
        let (_, cx) = cx.add_window_view(|window, cx| {
            let view = cx.new(|_| gpui_kit::Empty);
            Root::new(view, window, cx)
        });
        let editor =
            cx.update(|window, cx| draft.update(cx, |draft, cx| draft.editor(window, cx).unwrap()));

        type_into(&editor, "mine=2", cx);
        std::fs::write(&path, "theirs=1").unwrap();
        cx.update(|_, cx| {
            draft.update(cx, |draft, cx| {
                assert!(!draft.flush(cx));
                draft.retry(cx);
                assert!(draft.conflicted(), "Retry never replaces");
            });
        });
        assert_eq!(file(), "theirs=1");

        // changed again after the user was told: refused like the first
        std::fs::write(&path, "theirs=2").unwrap();
        cx.update(|_, cx| draft.update(cx, |draft, cx| draft.replace(cx)));
        assert_eq!(file(), "theirs=2");
        cx.update(|_, cx| draft.update(cx, |draft, cx| draft.replace(cx)));
        assert_eq!(file(), "mine=2");

        type_into(&editor, "mine=3", cx);
        std::fs::write(&path, "theirs=3").unwrap();
        cx.update(|window, cx| {
            draft.update(cx, |draft, cx| {
                assert!(!draft.flush(cx));
                draft.keep_file(window, cx);
                assert!(!draft.conflicted() && draft.error().is_none());
            });
        });
        cx.run_until_parked();
        assert_eq!(file(), "theirs=3");
        assert_eq!(editor.read_with(cx, |editor, _| editor.value()), "theirs=3");
        let kept = cx.read_from_clipboard().and_then(|item| item.text());
        assert_eq!(kept.as_deref(), Some("mine=3"));
        std::fs::remove_dir_all(dir).unwrap();
    }

    const SETTING_KEYS: [&str; 13] = [
        "language",
        "subtitles",
        "max_bitrate_mbps",
        "shaders",
        "video_quality",
        "seek",
        "theme",
        "hide_spoilers",
        "backdrops",
        "home_layout",
        "library_grouping",
        "audio",
        "auto_skip",
    ];

    fn saved_config() -> Value {
        json!({
            "device_id": "settings-test",
            "session": null,
            "movies_sort": "Year",
            "series_sort": "Rating",
            "volume": 37.0,
            "muted": true,
            "account_track_prefs": {"http://server": {"user": {
                "memory": {
                    "episode": {"audio": 2, "subtitle": 3, "subtitle_off": false}
                },
                "playback": {
                    "episode": {
                        "speed": 1.5,
                        "bitrate_set": true,
                        "max_bitrate_mbps": 10,
                        "subtitle_delay": -5.0
                    }
                },
                "series": {
                    "series": {
                        "audio_lang": "jpn",
                        "subtitle_lang": "eng",
                        "subtitles_enabled": true
                    }
                },
                "global": {
                    "audio_lang": "fre",
                    "subtitle_lang": null,
                    "subtitles_enabled": false
                }
            }}},
            "recent_searches": ["remember this"],
            "window": null,
            "language": {
                "audio_lang": "jpn",
                "subtitle_lang": "eng",
                "subtitles_enabled": true
            },
            "subtitles": {
                "scale": 150,
                "color": "#FFE66D",
                "position": 88,
                "background": true
            },
            "max_bitrate_mbps": 20,
            "shaders": "Anime4kQuality",
            "video_quality": "Fast",
            "seek": {"short": 5, "long": 300},
            "theme": theme::NAMES[1],
            "hide_spoilers": false,
            "backdrops": false,
            "home_layout": "Simple",
            "library_grouping": "Separate",
            "audio": {"passthrough": true, "loudness_norm": true},
            "auto_skip": false
        })
    }

    fn default_config() -> Config {
        serde_json::from_str(r#"{"device_id":"settings-default","session":null}"#).unwrap()
    }

    #[test]
    fn all_thirteen_settings_round_trip_to_another_config() {
        let source = saved_config();
        let config: Config = serde_json::from_value(source.clone()).unwrap();
        let mut target = default_config();
        target.settings = config.settings.clone();
        let saved = serde_json::to_value(target).unwrap();
        for key in SETTING_KEYS {
            assert_eq!(saved[key], source[key], "{key}");
        }
    }

    #[test]
    fn existing_config_keeps_its_serialization_shape() {
        let source = saved_config();
        let config: Config = serde_json::from_value(source.clone()).unwrap();
        let saved = serde_json::to_value(config).unwrap();
        assert_eq!(saved, source);
        let reloaded: Config = serde_json::from_value(saved).unwrap();
        assert_eq!(serde_json::to_value(reloaded).unwrap(), source);
    }

    #[test]
    fn a_custom_or_unset_theme_is_saved_as_it_was_read() {
        let custom = theme::export(theme::NAMES[0], None);
        for (name, custom) in [
            (json!(theme::CUSTOM), Some(custom)),
            (json!("from a newer version"), None),
            (Value::Null, None),
        ] {
            let mut source = saved_config();
            source["theme"] = name;
            if let Some(custom) = custom {
                source["custom_theme"] = json!(custom);
            }
            let config: Config = serde_json::from_value(source.clone()).unwrap();
            assert_eq!(serde_json::to_value(config).unwrap(), source);
        }
    }

    #[test]
    fn reset_restores_all_defaults_and_preserves_unrelated_config() {
        let source = saved_config();
        let mut config: Config = serde_json::from_value(source.clone()).unwrap();
        assert!(config.settings != Settings::default());
        config.settings = Settings::default();
        let saved = serde_json::to_value(config).unwrap();
        let expected = json!({
            "language": {
                "audio_lang": null,
                "subtitle_lang": null,
                "subtitles_enabled": null
            },
            "subtitles": {
                "scale": 100,
                "color": "#FFFFFF",
                "position": 100,
                "background": false
            },
            "max_bitrate_mbps": null,
            "shaders": "Off",
            "video_quality": "High",
            "seek": {"short": 10, "long": 60},
            "theme": null,
            "hide_spoilers": true,
            "backdrops": true,
            "home_layout": "Modern",
            "library_grouping": "Merged",
            "audio": {"passthrough": false, "loudness_norm": false},
            "auto_skip": true
        });
        assert_eq!(
            saved.as_object().unwrap().len(),
            source.as_object().unwrap().len()
        );
        for (key, value) in source.as_object().unwrap() {
            assert!(saved.get(key).is_some(), "missing key: {key}");
            if SETTING_KEYS.contains(&key.as_str()) {
                assert_eq!(saved[key], expected[key], "{key}");
            } else {
                assert_eq!(&saved[key], value, "{key}");
            }
        }
    }

    #[test]
    fn absent_or_unknown_theme_uses_the_default() {
        let mut config = default_config();
        assert_eq!(theme::active(&config.settings), theme::NAMES[0]);
        config.settings.theme = Some("unknown theme".into());
        assert_eq!(theme::active(&config.settings), theme::NAMES[0]);
    }
}
