//! Poster and wide cards for grids and rows, built on the art blocks in `art`.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::OnClick;
use super::art::{
    art_tile, check_badge, focus_frame, full_caption, image, play_scrim, progress_bar,
};
use crate::design::{color, font, gap, shadow, text};
use crate::jellyfin::{Api, Item, Kind};

/// How a card is drawn where it sits.
#[derive(Clone, Copy)]
pub struct CardSlot {
    pub width: Pixels,
    /// The keyboard is on it.
    pub focused: bool,
}

/// Whether one line of `text` at `size` is cut off at `width`.
fn is_cut(text: &str, size: Pixels, width: Pixels, window: &Window, cx: &App) -> bool {
    let text: SharedString = text.replace('\n', " ").into();
    let mut run = window.text_style().to_run(text.len());
    run.font.family = font::ui(cx);
    let line = window.text_system().shape_line(text, size, &[run], None);
    line.width > width
}

/// `poster_card` art; only the play button (`on_play`) plays.
fn poster_art(
    api: &Api,
    item: &Item,
    slot: CardSlot,
    full: Option<SharedString>,
    on_play: OnClick,
    cx: &App,
) -> AnyElement {
    art_tile("poster-art", slot.width, slot.width * 1.5, cx)
        .id(ElementId::Name(format!("poster-art-{}", item.id).into()))
        .child(image(api.poster_url(item), cx))
        .child(play_scrim("poster-art", Some(on_play)).shown(slot.focused))
        .when(item.user_data.played, |this| this.child(check_badge()))
        .when(slot.focused, |this| {
            this.shadow(shadow::lg())
                .children(full.map(|full| full_caption(full, false)))
                .child(focus_frame(cx))
        })
        .into_any_element()
}

/// `poster_card` year row.
fn poster_meta(item: &Item, cx: &App) -> AnyElement {
    div()
        .h(text::line(text::meta()))
        .line_height(text::line(text::meta()))
        .text_size(text::meta())
        .text_color(color::muted_foreground(cx))
        .child(
            item.production_year
                .map(|y| y.to_string())
                .unwrap_or_default(),
        )
        .into_any_element()
}

/// Title over its muted meta line, set tight.
fn caption_stack(title: impl IntoElement, meta: impl IntoElement) -> Div {
    v_flex().gap(gap::tight()).child(title).child(meta)
}

/// 2:3 poster, title, year; check badge when played. Fixed height so grid rows stay uniform.
/// The whole card opens (`on_open`); only the play button plays (`on_play`).
pub fn poster_card(
    api: &Api,
    item: &Item,
    slot: CardSlot,
    on_play: OnClick,
    on_open: OnClick,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let primary = color::primary(cx);
    let name: SharedString = item.name.clone().into();
    // a cut-off title is shown in full on hover and on focus
    let full: Option<SharedString> =
        is_cut(&name, text::body(), slot.width, window, cx).then(|| match item.production_year {
            Some(year) => format!("{name} ({year})").into(),
            None => name.clone(),
        });
    let title = div()
        .id(ElementId::Name(format!("poster-title-{}", item.id).into()))
        .h(text::line(text::body()))
        .line_height(text::line(text::body()))
        .text_size(text::body())
        .truncate()
        .group_hover("poster", |this| this.text_color(primary))
        .when(slot.focused, |this| this.text_color(primary))
        .when_some(full.clone(), |this, full| {
            this.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
        })
        .child(name);
    v_flex()
        .id(SharedString::from(item.id.clone()))
        .w(slot.width)
        .gap(gap::item())
        .cursor_pointer()
        .group("poster")
        .on_click(on_open)
        .child(poster_art(api, item, slot, full, on_play, cx))
        .child(caption_stack(title, poster_meta(item, cx)))
        .into_any_element()
}

/// 16:9 art, title, `S2E3 · Name` or year, progress bar. For Continue Watching and Next Up.
/// Art plays (`on_play`); the title/subtitle open the detail page (`on_open`).
pub fn wide_card(
    item: &Item,
    still: Option<String>,
    slot: CardSlot,
    on_play: OnClick,
    on_open: OnClick,
    window: &Window,
    cx: &App,
) -> AnyElement {
    let width = slot.width;
    let (primary, muted_fg) = (color::primary(cx), color::muted_foreground(cx));
    let (title, subtitle) = match item.kind {
        Kind::Episode => (
            item.series_name.clone().unwrap_or_default(),
            item.episode_label(),
        ),
        _ => (
            item.name.clone(),
            item.production_year
                .map(|y| y.to_string())
                .unwrap_or_default(),
        ),
    };
    let cut = is_cut(&title, text::body(), width, window, cx)
        || is_cut(&subtitle, text::meta(), width, window, cx);
    let full: Option<SharedString> = cut.then(|| match subtitle.as_str() {
        "" => title.clone().into(),
        _ => format!("{title} \u{b7} {subtitle}").into(),
    });
    v_flex()
        .w(width)
        .flex_shrink_0()
        .gap(gap::item())
        .child(
            art_tile("wide-art", width, width * (9. / 16.), cx)
                .id(ElementId::Name(format!("wide-art-{}", item.id).into()))
                .cursor_pointer()
                .on_click(on_play)
                .child(image(still, cx))
                .child(play_scrim("wide-art", None).shown(slot.focused))
                .when_some(
                    item.user_data.played_percentage.filter(|p| *p > 0.),
                    |this, p| {
                        this.child(progress_bar(
                            ElementId::Name(format!("wide-progress-{}", item.id).into()),
                            p,
                            cx,
                        ))
                    },
                )
                .when(slot.focused, |this| {
                    this.shadow(shadow::lg())
                        // at the top, clear of the progress bar
                        .children(full.clone().map(|full| full_caption(full, true)))
                        .child(focus_frame(cx))
                }),
        )
        .child(
            v_flex()
                .id(ElementId::Name(format!("wide-title-{}", item.id).into()))
                .group("card-title")
                .gap(gap::tight())
                .cursor_pointer()
                .on_click(on_open)
                .when_some(full, |this, full| {
                    this.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
                })
                .child(
                    div()
                        .text_size(text::body())
                        .line_height(text::line(text::body()))
                        .truncate()
                        .group_hover("card-title", |this| this.text_color(primary))
                        .when(slot.focused, |this| this.text_color(primary))
                        .child(title),
                )
                .child(
                    div()
                        .text_size(text::meta())
                        .line_height(text::line(text::meta()))
                        .text_color(muted_fg)
                        .truncate()
                        .child(subtitle),
                ),
        )
        .into_any_element()
}
