//! When playback keeps running out of data, for Auto quality.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Auto lowers the quality at this many stalls within `STALL_WINDOW`.
const STALLS: usize = 3;
const STALL_WINDOW: Duration = Duration::from_secs(120);
/// Waiting for data this soon after a start or a seek is to be expected.
const SETTLING: Duration = Duration::from_secs(10);

/// When playback ran out of data, leaving out the waits a start or a seek causes.
#[derive(Default)]
pub(super) struct Stalls {
    /// `None` until the file has started.
    quiet_until: Option<Instant>,
    at: VecDeque<Instant>,
}

impl Stalls {
    pub(super) fn settle(&mut self, now: Instant) {
        self.quiet_until = Some(now + SETTLING);
    }

    /// Counts a stall at `now`; whether that makes too many.
    pub(super) fn one_too_many(&mut self, now: Instant) -> bool {
        if self.quiet_until.is_none_or(|until| now < until) {
            return false;
        }
        self.at.push_back(now);
        self.at.retain(|at| now.duration_since(*at) <= STALL_WINDOW);
        self.at.len() >= STALLS
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[test]
    fn auto_counts_only_stalls_a_start_or_seek_does_not_explain() {
        let start = std::time::Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut stalls = super::Stalls::default();
        // still opening
        assert!(!stalls.one_too_many(at(1)));
        stalls.settle(at(2));
        for second in [5, 8, 11] {
            assert!(!stalls.one_too_many(at(second)), "{second}");
        }
        stalls.settle(at(20));
        for (second, too_many) in [(25, false), (40, false), (50, false), (60, true)] {
            assert_eq!(stalls.one_too_many(at(second)), too_many, "{second}");
        }
        // far apart, they are hiccups
        let mut stalls = super::Stalls::default();
        stalls.settle(at(0));
        for second in [100, 300, 500, 700] {
            assert!(!stalls.one_too_many(at(second)));
        }
    }
}
