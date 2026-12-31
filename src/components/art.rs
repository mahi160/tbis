//! Art building blocks: the rounded tile, image with placeholder, and overlays
//! (play scrim, watched check, progress) shared by cards and episode rows.

use std::time::{Duration, Instant};

use gpui_kit::component::progress::Progress;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use super::OnClick;
use super::logo::logo_mark;
use crate::design::overlay::{self, black};
use crate::design::{color, gap, icon, opacity, radius, shadow, sp, text};

/// Poster/thumbnail base: relative, rounded, clipped, lifts while `group` is hovered.
/// gpui resolves `group` to the nearest ancestor of that name, so each tile hovers alone;
/// pass the same name to its `play_scrim`.
pub fn art_tile(group: &'static str, width: Pixels, height: Pixels, cx: &App) -> Div {
    div()
        .group(group)
        .relative()
        .w(width)
        .h(height)
        .rounded(radius::base())
        .overflow_hidden()
        .bg(color::muted(cx))
        .shadow(shadow::sm())
        .group_hover(group, |this| this.shadow(shadow::lg()))
}

const FADE_IN: Duration = Duration::from_millis(150);
const FADE_OUT: Duration = Duration::from_millis(120);

/// Per-tile scrim fade. `generation` 0 means never hovered: static, no animation.
struct Fade {
    generation: u64,
    visible: bool,
    from: f32,
    since: Instant,
}

impl Fade {
    /// Opacity right now, mid-fade included, so a reversal starts where the eye is.
    fn current(&self) -> f32 {
        let (target, dur) = if self.visible {
            (1., FADE_IN)
        } else {
            (0., FADE_OUT)
        };
        let t = (self.since.elapsed().as_secs_f32() / dur.as_secs_f32()).min(1.);
        self.from + (target - self.from) * ease_out_quint()(t)
    }
}

/// Centered play button over the art that fades in on hover and out on leave
/// (Photon's play scrim). gpui has no hover transitions, so each hover change
/// restarts an animation under a new element id. With `on_play` the button
/// itself is clickable and swallows the click so a parent's click (open) doesn't
/// also fire. `group` only namespaces element ids.
#[derive(IntoElement)]
pub struct PlayScrim {
    group: &'static str,
    on_play: Option<OnClick>,
    shown: bool,
}

pub fn play_scrim(group: &'static str, on_play: Option<OnClick>) -> PlayScrim {
    PlayScrim {
        group,
        on_play,
        shown: false,
    }
}

impl PlayScrim {
    /// Up without the pointer, for the keyboard's item.
    pub fn shown(mut self, shown: bool) -> Self {
        self.shown = shown;
        self
    }
}

impl RenderOnce for PlayScrim {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let group = self.group;
        let fade = window.use_keyed_state(
            ElementId::Name(format!("{group}-fade").into()),
            cx,
            |_, _| Fade {
                generation: 0,
                visible: false,
                from: 0.,
                since: Instant::now(),
            },
        );
        let (generation, visible, from) = {
            let f = fade.read(cx);
            (f.generation, f.visible, f.from)
        };
        let target = if visible { 1. } else { 0. };

        // Hover lives on this stable host: the animated layer below gets a new id per
        // fade, and a listener on a vanished element may be told it is unhovered.
        let host = div()
            .id(ElementId::Name(format!("{group}-scrim").into()))
            .absolute()
            .inset_0()
            .on_hover(move |hovered, _, cx| {
                fade.update(cx, |f, cx| {
                    if f.visible != *hovered {
                        (f.from, f.since) = (f.current(), Instant::now());
                        f.visible = *hovered;
                        f.generation += 1;
                        cx.notify();
                    }
                })
            });
        let scrim = div()
            .absolute()
            .inset_0()
            .rounded(radius::base())
            .flex()
            .items_center()
            .justify_center()
            .bg(black(0.35))
            .child(
                div()
                    .id(ElementId::Name(format!("{group}-play").into()))
                    .size(sp(11.))
                    .rounded(radius::base())
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(color::primary(cx))
                    .text_color(color::primary_foreground(cx))
                    .when_some(self.on_play, |this, on_play| {
                        this.cursor_pointer()
                            .tooltip(|window, cx| Tooltip::new("Play").build(window, cx))
                            .on_click(move |event, window, cx| {
                                cx.stop_propagation();
                                on_play(event, window, cx)
                            })
                    })
                    .child(Icon::new(IconName::Play)),
            );

        if self.shown {
            return scrim.opacity(1.).into_any_element();
        }
        if generation == 0 {
            return host.child(scrim.opacity(0.)).into_any_element();
        }
        let animation =
            Animation::new(if visible { FADE_IN } else { FADE_OUT }).with_easing(ease_out_quint());
        host.child(scrim.with_animation(
            ElementId::NamedInteger(format!("{group}-fade").into(), generation),
            animation,
            move |this, delta| this.opacity(from + (target - from) * delta),
        ))
        .into_any_element()
    }
}

/// Ring around the art the keyboard is on; add it last so it paints over the image.
pub fn focus_frame(cx: &App) -> Div {
    div()
        .absolute()
        .inset_0()
        .rounded(radius::base())
        .border_1()
        .border_color(color::ring(cx))
}

/// A cut-off caption in full, over the top or bottom of its art, so nothing reflows.
pub fn full_caption(label: SharedString, at_top: bool) -> Div {
    div()
        .absolute()
        .left(gap::item())
        .right(gap::item())
        .map(|this| {
            if at_top {
                this.top(gap::item())
            } else {
                this.bottom(gap::item())
            }
        })
        .p(gap::item())
        .rounded(radius::base())
        .bg(overlay::CARD)
        .text_size(text::meta())
        .line_height(text::line(text::meta()))
        .text_color(overlay::WHITE)
        .child(label)
}

/// Dark tinted check in the top-right corner of a relative image box.
pub fn check_badge() -> Div {
    div()
        .absolute()
        .top(gap::item())
        .right(gap::item())
        .size(sp(6.))
        .rounded(radius::base())
        .flex()
        .items_center()
        .justify_center()
        .bg(overlay::SCRIM)
        .text_color(overlay::WHITE)
        .child(Icon::new(IconName::Check).size(icon::sm()))
}

/// gpui-kit Progress inset from the bottom of a relative image box; `percent` is 0..100.
/// Inset, not edge-to-edge: flush it would need the box's corner radius, which
/// `overflow_hidden` can't clip to. Vega Progress: `h-1.5 rounded-full`.
pub fn progress_bar(id: impl Into<ElementId>, percent: f64, cx: &App) -> Progress {
    Progress::new(id)
        .with_size(gpui_kit::component::Size::Size(sp(
            crate::design::tokens().progress_height
        )))
        .value(percent as f32)
        .color(color::primary(cx))
        .absolute()
        .bottom(gap::item())
        .left(gap::item())
        .right(gap::item())
        .w_auto()
}

/// Muted rounded tile with its content centered, shown in place of a missing picture.
pub(super) fn fallback_tile(muted: Hsla) -> Div {
    div()
        .rounded(radius::base())
        .bg(muted)
        .flex()
        .items_center()
        .justify_center()
}

/// Image filling its `relative` parent; the tbis mark on a muted tile when missing.
/// Corner radius has to sit on the image itself: a wrapping div's
/// `overflow_hidden` clips to a plain rectangle, not to its rounded shape.
/// Absolute so the box, not the picture's own aspect ratio (which gpui's `img`
/// adopts), sets the height; otherwise art taller than its box spills past the
/// rounded bottom corners.
pub fn image(url: Option<String>, cx: &App) -> AnyElement {
    let (muted, muted_fg, radius) = (
        color::muted(cx),
        color::muted_foreground(cx),
        radius::base(),
    );
    let placeholder = move || {
        fallback_tile(muted)
            .size_full()
            .child(logo_mark(sp(8.)).text_color(muted_fg.opacity(opacity::HALF)))
            .into_any_element()
    };
    match url {
        Some(url) => near_screen(move |size| {
            img(url)
                .w(size.width)
                .h(size.height)
                .rounded(radius)
                .object_fit(ObjectFit::Cover)
                .with_fallback(placeholder)
                .into_any_element()
        })
        .into_any_element(),
        None => placeholder(),
    }
}

/// Fills its `relative` parent with `art`, built only on or near the screen. A row or grid
/// lays out every card it has, and gpui decodes every image laid out, into memory and
/// again into graphics memory.
fn near_screen(art: impl FnOnce(Size<Pixels>) -> AnyElement + 'static) -> impl IntoElement {
    canvas(
        move |bounds, window, cx| {
            let view = window.viewport_size();
            // a row's next page to either side, and the row below
            let near = Bounds {
                origin: point(-view.width, -view.height / 4.),
                size: size(view.width * 3., view.height * 1.5),
            };
            near.intersects(&bounds).then(|| {
                let mut art = art(bounds.size);
                art.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                art
            })
        },
        |_, art, window, cx| {
            if let Some(mut art) = art {
                art.paint(window, cx);
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

/// Fixed-size rounded image box, e.g. a poster beside a header or a result row.
pub fn thumb(url: Option<String>, width: Pixels, height: Pixels, cx: &App) -> Div {
    div()
        .w(width)
        .h(height)
        .flex_shrink_0()
        .relative()
        .rounded(radius::base())
        .overflow_hidden()
        .child(image(url, cx))
}

#[cfg(test)]
mod tests {
    // the glob below brings gpui's `test` attribute, which would shadow the built-in one
    use core::prelude::v1::test;
    use std::sync::{Arc, Mutex};

    use gpui_kit::http_client::{FakeHttpClient, Response};

    use super::*;

    /// One tile in view and one `far` to the side of it, another below.
    struct Page {
        far: Pixels,
    }

    impl Render for Page {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let tile = |name: &str| {
                let url = format!("https://jf/{name}");
                thumb(Some(url), px(10.), px(10.), cx)
            };
            let (seen, side, below) = (tile("seen"), tile("side"), tile("below"));
            div()
                .size_full()
                .relative()
                .child(seen)
                .child(div().absolute().top_0().left(self.far).child(side))
                .child(div().absolute().left_0().top(self.far).child(below))
        }
    }

    #[gpui_kit::test]
    fn art_far_off_screen_is_fetched_only_once_it_comes_near(cx: &mut TestAppContext) {
        let fetched = Arc::new(Mutex::new(Vec::new()));
        let log = fetched.clone();
        cx.update(|cx| {
            gpui_kit::component::init(cx);
            cx.set_http_client(FakeHttpClient::create(move |request| {
                log.lock().unwrap().push(request.uri().path().to_string());
                async { Ok(Response::builder().status(404).body(Default::default())?) }
            }))
        });
        let (view, cx) = cx.add_window_view(|_, _| Page { far: px(100_000.) });
        cx.run_until_parked();
        assert_eq!(*fetched.lock().unwrap(), ["/seen"]);

        view.update(cx, |page, cx| {
            page.far = px(20.);
            cx.notify();
        });
        cx.run_until_parked();
        let mut all = fetched.lock().unwrap().clone();
        all.sort();
        assert_eq!(all, ["/below", "/seen", "/side"]);
    }
}
