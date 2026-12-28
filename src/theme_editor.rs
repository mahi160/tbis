//! Custom theme dialog (Settings > Appearance): paste a theme or import a `.json` file,
//! see why it can't apply or where its contrast falls short, and Apply it as the
//! Custom theme. Copy as JSON copies the theme as edited, to share it.

use std::io::Read as _;
use std::path::Path;

use gpui_kit::component::input::{InputEvent, TextareaState};
use gpui_kit::component::{Disableable as _, WindowExt as _, h_flex, v_flex};
use gpui_kit::*;

use crate::components::button::{VegaSize as _, outline_button, primary_button};
use crate::components::dialog::vega_dialog;
use crate::components::input::code_area;
use crate::components::typography::{caption, error_text};
use crate::config::Settings;
use crate::design::{gap, size};
use crate::theme;

/// What stands between the text and Apply: the error, or the contrast warnings.
type Check = Result<Vec<String>, String>;

fn check(json: &str) -> Check {
    theme::parse_custom(json).map(|theme| theme::contrast_warnings(&theme))
}

pub struct ThemeEditor {
    settings: Entity<Settings>,
    text: Entity<TextareaState>,
    check: Check,
    /// Why the last Import read nothing; the text, and `check`, are as before it.
    import_error: Option<String>,
    _changed: Subscription,
}

impl ThemeEditor {
    /// Opens the dialog over `window`, starting from the custom theme, else the active one.
    pub fn open(settings: Entity<Settings>, window: &mut Window, cx: &mut App) {
        let editor = cx.new(|cx| Self::new(settings, window, cx));
        window.open_dialog(cx, move |dialog, _, _| {
            vega_dialog(dialog)
                .title("Custom theme")
                .w(size::dialog_w())
                .child(editor.clone())
        });
    }

    fn new(settings: Entity<Settings>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let start = {
            let s = settings.read(cx);
            s.custom_theme
                .clone()
                .unwrap_or_else(|| theme::export(theme::active(s), None))
        };
        let text = cx.new(|cx| {
            TextareaState::new(window, cx)
                // capped so the dialog's buttons stay on screen; longer text scrolls
                .auto_grow(8, 14)
                .default_value(start.clone())
        });
        let _changed = cx.subscribe(&text, |this, text, event: &InputEvent, cx| {
            if let InputEvent::Change = event {
                this.check = check(&text.read(cx).value());
                this.import_error = None;
                cx.notify();
            }
        });
        Self {
            settings,
            text,
            check: check(&start),
            import_error: None,
            _changed,
        }
    }

    fn apply(&mut self, cx: &mut Context<Self>) {
        if self.check.is_err() {
            return;
        }
        let json = self.text.read(cx).value().to_string();
        self.settings.update(cx, |settings, cx| {
            settings.custom_theme = Some(json);
            settings.theme = Some(theme::CUSTOM.into());
            cx.notify();
        });
    }

    /// Copies the text as edited, completed and formatted when it parses.
    fn copy(&self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text.read(cx).value().to_string();
        let (json, note) = match theme::parse_custom(&text) {
            Ok(theme) => (
                serde_json::to_string_pretty(&theme).expect("theme serializes"),
                "Theme copied as JSON",
            ),
            Err(_) => (text, "Copied the text as written; it is not a valid theme"),
        };
        cx.write_to_clipboard(ClipboardItem::new_string(json));
        window.push_notification(note, cx);
    }

    /// Replaces the text with a picked file's.
    fn import(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Import".into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let path = match picked.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Ok(None)) | Err(_) => None,
                Ok(Err(err)) => {
                    crate::log::write(&format!("theme file picker failed: {err}"));
                    None
                }
            };
            let Some(path) = path else { return };
            let read = cx
                .background_spawn({
                    let path = path.clone();
                    async move { read_theme(&path) }
                })
                .await;
            this.update_in(cx, |this, window, cx| {
                this.imported(&path, read, window, cx);
            })
            .ok();
        })
        .detach();
    }

    fn imported(
        &mut self,
        path: &Path,
        read: Result<String, String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match read {
            Ok(json) => {
                self.check = check(&json);
                self.import_error = None;
                self.text
                    .update(cx, |text, cx| text.set_value(json, window, cx));
            }
            Err(err) => {
                self.import_error = Some(format!("Couldn't read {}: {err}", path.display()));
            }
        }
        cx.notify();
    }
}

/// The file's text, reading no more than a theme may be: its size can grow after it is
/// asked for, and some files report none.
fn read_theme(path: &Path) -> Result<String, String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| {
            let limit = theme::MAX_CUSTOM_BYTES as u64 + 1;
            file.take(limit).read_to_string(&mut text)
        })
        .map_err(|err| err.to_string())?;
    if text.len() > theme::MAX_CUSTOM_BYTES {
        return Err("too large for a theme".to_owned());
    }
    Ok(text)
}

impl Render for ThemeEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = match &self.check {
            Err(err) => Some(error_text(err.clone(), cx)),
            Ok(warnings) if !warnings.is_empty() => Some(
                v_flex()
                    .gap(gap::tight())
                    .child(caption("Low contrast, may be hard to read:", cx))
                    .children(warnings.iter().map(|w| caption(w.clone(), cx))),
            ),
            Ok(_) => None,
        };
        v_flex()
            .gap(gap::item())
            .child(caption(
                "Leave out any key to keep the default theme's value. Colors are hex or \
                 oklch(L C H) and must be opaque.",
                cx,
            ))
            .child(code_area(&self.text, cx))
            .children(status)
            .children(self.import_error.clone().map(|err| error_text(err, cx)))
            .child(
                h_flex()
                    .gap(gap::item())
                    .justify_end()
                    .child(
                        outline_button("theme-import", "Import file\u{2026}", cx)
                            .sm()
                            .on_click(cx.listener(|this, _, window, cx| this.import(window, cx))),
                    )
                    .child(
                        outline_button("theme-copy", "Copy as JSON", cx)
                            .sm()
                            .on_click(cx.listener(|this, _, window, cx| this.copy(window, cx))),
                    )
                    .child(
                        primary_button("theme-apply", "Apply")
                            .sm()
                            .disabled(self.check.is_err())
                            .on_click(cx.listener(|this, _, _, cx| this.apply(cx))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use gpui_kit::component::Root;
    use gpui_kit::{AppContext as _, TestAppContext};

    use super::{ThemeEditor, read_theme};
    use crate::config::Settings;

    #[gpui_kit::test]
    fn a_failed_import_leaves_the_draft_applying(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            crate::theme::init(&crate::config::unloadable(), cx);
        });
        let mut editor = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let settings = cx.new(|_| Settings::default());
            let view = cx.new(|cx| ThemeEditor::new(settings, window, cx));
            editor = Some(view.clone());
            Root::new(view, window, cx)
        });
        let editor = editor.expect("the window builds its view");
        cx.update(|window, cx| {
            editor.update(cx, |editor, cx| {
                let missing = Path::new("/nonexistent/theme.json");
                let read = read_theme(missing);
                assert!(read.is_err());
                editor.imported(missing, read, window, cx);
                assert!(editor.check.is_ok() && editor.import_error.is_some());
            });
        });
    }
}
