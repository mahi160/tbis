//! Poster and wide cards for grids and rows, built on the art blocks in `art`.

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::OnClick;
use super::art::{
    art_tile, check_badge, focus_frame, full_caption, image, play_scrim, progress_bar,
};
use super::list::named;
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

/// The production year, empty when unknown.
fn year_label(item: &Item) -> String {
    item.production_year
        .map(|y| y.to_string())
        .unwrap_or_default()
}

/// One line of card title: truncated, primary while `group` is hovered or `focused`.
fn card_title(title: impl IntoElement, group: &'static str, focused: bool, primary: Hsla) -> Div {
    div()
        .text_size(text::body())
        .line_height(text::line(text::body()))
        .truncate()
        .group_hover(group, |this| this.text_color(primary))
        .when(focused, |this| this.text_color(primary))
        .child(title)
}

/// `element` showing `full`, a cut-off title, as its tooltip.
fn full_tooltip<E: StatefulInteractiveElement + FluentBuilder>(
    element: E,
    full: Option<SharedString>,
) -> E {
    element.when_some(full, |this, full| {
        this.tooltip(move |window, cx| Tooltip::new(full.clone()).build(window, cx))
    })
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
        .child(year_label(item))
        .into_any_element()
}

/// What a screen reader calls a card: its non-empty parts.
fn spoken(title: &str, meta: &str, state: Option<&str>) -> String {
    let parts = [Some(title), Some(meta), state].into_iter().flatten();
    parts
        .filter(|p| !p.is_empty())
        .collect::<Vec<_>>()
        .join(", ")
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
        is_cut(&name, text::body(), slot.width, window, cx).then(|| {
            match year_label(item).as_str() {
                "" => name.clone(),
                year => format!("{name} ({year})").into(),
            }
        });
    let title = card_title(name, "poster", slot.focused, primary)
        .h(text::line(text::body()))
        .id(ElementId::Name(format!("poster-title-{}", item.id).into()));
    let title = full_tooltip(title, full.clone());
    let spoken = spoken(
        &item.name,
        &year_label(item),
        item.user_data.played.then_some("watched"),
    );
    named(
        v_flex().id(SharedString::from(item.id.clone())),
        spoken,
        slot.focused,
    )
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
        _ => (item.name.clone(), year_label(item)),
    };
    let cut = is_cut(&title, text::body(), width, window, cx)
        || is_cut(&subtitle, text::meta(), width, window, cx);
    let full: Option<SharedString> = cut.then(|| match subtitle.as_str() {
        "" => title.clone().into(),
        _ => format!("{title} \u{b7} {subtitle}").into(),
    });
    let (spoken_title, spoken_subtitle) = (title.clone(), subtitle.clone());
    let caption = v_flex()
        .id(ElementId::Name(format!("wide-title-{}", item.id).into()))
        .group("card-title")
        .gap(gap::tight())
        .cursor_pointer()
        .on_click(on_open);
    let caption = full_tooltip(caption, full.clone())
        .child(card_title(title, "card-title", slot.focused, primary))
        .child(
            div()
                .text_size(text::meta())
                .line_height(text::line(text::meta()))
                .text_color(muted_fg)
                .truncate()
                .child(subtitle),
        );
    let progress = item.user_data.played_percentage.filter(|p| *p > 0.);
    let watched = progress.map(|p| format!("{p:.0}% watched"));
    let spoken = spoken(&spoken_title, &spoken_subtitle, watched.as_deref());
    let id = ElementId::Name(format!("wide-card-{}", item.id).into());
    named(v_flex().id(id), spoken, slot.focused)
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
                .when_some(progress, |this, p| {
                    this.child(progress_bar(
                        ElementId::Name(format!("wide-progress-{}", item.id).into()),
                        p,
                        cx,
                    ))
                })
                .when(slot.focused, |this| {
                    this.shadow(shadow::lg())
                        // at the top, clear of the progress bar
                        .children(full.map(|full| full_caption(full, true)))
                        .child(focus_frame(cx))
                }),
        )
        .child(caption)
        .into_any_element()
}
