//! Whether a page's data is current: the one staleness rule every page follows.

use std::time::{Duration, Instant};

use gpui_kit::{App, Global};

/// Without push, data this old reloads when its page shows again.
const FRESH_FOR: Duration = Duration::from_secs(60);

/// Whether the server's push connection is up. With it, pages stay current until a
/// pushed change marks them stale; without it, they also go stale with age.
#[derive(Clone, Copy, Default)]
pub struct Push(pub bool);

impl Global for Push {}

pub fn push_connected(cx: &App) -> bool {
    cx.try_global::<Push>().is_some_and(|push| push.0)
}

/// When a page's data last loaded; `None` until it loads, or once marked stale.
#[derive(Default)]
pub struct Freshness {
    loaded_at: Option<Instant>,
}

impl Freshness {
    pub fn loaded() -> Self {
        Self {
            loaded_at: Some(Instant::now()),
        }
    }

    pub fn mark_loaded(&mut self) {
        self.loaded_at = Some(Instant::now());
    }

    pub fn mark_stale(&mut self) {
        self.loaded_at = None;
    }

    pub fn is_loaded(&self) -> bool {
        self.loaded_at.is_some()
    }

    /// Whether showing the page should reload it.
    pub fn needs_reload(&self, cx: &App) -> bool {
        self.loaded_at
            .is_none_or(|at| !push_connected(cx) && at.elapsed() >= FRESH_FOR)
    }
}
