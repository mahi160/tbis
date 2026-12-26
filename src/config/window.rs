//! The main window's saved size and position.

use gpui_kit::{Bounds, Pixels, Size, WindowBounds, size};
use serde::{Deserialize, Serialize};

use crate::design;

/// Restore bounds of the main window; fullscreen is saved as its windowed bounds.
#[derive(Clone, Copy, Serialize, Deserialize)]
pub struct WindowState {
    pub bounds: Bounds<Pixels>,
    pub maximized: bool,
}

impl From<WindowBounds> for WindowState {
    fn from(bounds: WindowBounds) -> Self {
        match bounds {
            WindowBounds::Windowed(bounds) | WindowBounds::Fullscreen(bounds) => Self {
                bounds,
                maximized: false,
            },
            WindowBounds::Maximized(bounds) => Self {
                bounds,
                maximized: true,
            },
        }
    }
}

impl WindowState {
    /// `displays` are their usable areas. `None` when none shows enough of the title bar
    /// to take hold of (e.g. its monitor was unplugged). The size is kept within that
    /// display, but not under `min`.
    pub fn restore(self, displays: &[Bounds<Pixels>], min: Size<Pixels>) -> Option<WindowBounds> {
        let grip = design::window::GRIP;
        let title_bar = Bounds::new(
            self.bounds.origin,
            size(self.bounds.size.width, grip.height),
        );
        let display = displays.iter().find(|display| {
            let shown = display.intersect(&title_bar).size;
            shown.width >= grip.width && shown.height >= grip.height / 2.
        })?;
        let bounds = Bounds::new(
            self.bounds.origin,
            size(
                (self.bounds.size.width.min(display.size.width)).max(min.width),
                (self.bounds.size.height.min(display.size.height)).max(min.height),
            ),
        );
        Some(if self.maximized {
            WindowBounds::Maximized(bounds)
        } else {
            WindowBounds::Windowed(bounds)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::WindowState;
    use gpui_kit::{Bounds, WindowBounds, point, px, size};

    #[test]
    fn restores_only_on_a_visible_display() {
        let display = Bounds::new(point(px(0.), px(0.)), size(px(1440.), px(900.)));
        let min = size(px(800.), px(560.));
        let saved = |x: f32, w: f32| WindowState {
            bounds: Bounds::new(point(px(x), px(40.)), size(px(w), px(700.))),
            maximized: false,
        };

        let Some(WindowBounds::Windowed(b)) = saved(100., 1000.).restore(&[display], min) else {
            panic!("on-screen bounds restore windowed");
        };
        assert_eq!(b.origin.x, px(100.));
        assert!(
            saved(3000., 1000.).restore(&[display], min).is_none(),
            "off-screen"
        );
        let Some(WindowBounds::Windowed(b)) = saved(100., 300.).restore(&[display], min) else {
            panic!();
        };
        assert_eq!(b.size.width, px(800.), "clamped to minimum");
    }

    #[test]
    fn needs_a_title_bar_to_take_hold_of() {
        let work = Bounds::new(point(px(0.), px(25.)), size(px(1440.), px(850.)));
        let left = Bounds::new(point(px(-1280.), px(0.)), size(px(1280.), px(720.)));
        let min = size(px(800.), px(560.));
        let restored = |x: f32, y: f32, w: f32| {
            let state = WindowState {
                bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(700.))),
                maximized: false,
            };
            state.restore(&[work, left], min)
        };
        assert!(restored(1439., 40., 1000.).is_none(), "one pixel wide");
        assert!(restored(100., -600., 1000.).is_none(), "title bar above");
        assert!(restored(100., 874., 1000.).is_none(), "under the taskbar");
        assert!(restored(-900., 10., 800.).is_some(), "left-hand display");
        let Some(WindowBounds::Windowed(b)) = restored(0., 25., 3000.) else {
            panic!();
        };
        assert_eq!(b.size.width, px(1440.), "kept within the display");
    }
}
