//! The watch stats themselves, and the date and duration helpers behind them.

use std::collections::HashMap;

use chrono::{DateTime, Days, NaiveDate, TimeZone};

use crate::jellyfin::{Item, Kind};

const WEEKS: i64 = 12;
const TOP_SERIES: usize = 5;
const TICKS_PER_HOUR: f64 = 36_000_000_000.;

#[derive(Debug, Default, PartialEq)]
pub struct WatchStats {
    /// Hours.
    pub(super) last_7_days: f64,
    pub(super) last_30_days: f64,
    pub(super) all_time: f64,
    pub(super) movies: usize,
    pub(super) episodes: usize,
    /// (Series name, Episodes finished), most first.
    pub(super) top_series: Vec<(String, usize)>,
    /// (week start `MM-DD`, hours), oldest first, `WEEKS` long.
    pub(super) weekly: Vec<(String, f64)>,
}

impl WatchStats {
    /// Days are those of `zone`, in which `today` is the current one.
    pub(super) fn compute<Tz: TimeZone>(items: &[Item], today: NaiveDate, zone: &Tz) -> Self {
        let mut stats = Self::default();
        let first_week = today - Days::new(WEEKS as u64 * 7 - 1);
        let mut weekly = vec![0.; WEEKS as usize];
        // by id, else by name for a server that sends none: titles are not unique
        let mut series: HashMap<(bool, &str), (Option<&str>, usize)> = HashMap::new();
        for item in items {
            let hours = item.run_time_ticks.unwrap_or(0) as f64 / TICKS_PER_HOUR;
            stats.all_time += hours * f64::from(item.user_data.play_count.max(1));
            match item.kind {
                Kind::Movie => stats.movies += 1,
                Kind::Episode => {
                    stats.episodes += 1;
                    let name = item.series_name.as_deref();
                    let key = (item.series_id.as_deref().map(|id| (true, id)))
                        .or_else(|| name.map(|name| (false, name)));
                    if let Some(key) = key {
                        let (label, count) = series.entry(key).or_default();
                        *label = label.or(name);
                        *count += 1;
                    }
                }
                Kind::Series | Kind::Other => {}
            }
            let Some(day) = item
                .user_data
                .last_played_date
                .as_deref()
                .and_then(|at| day_of(at, zone))
            else {
                continue;
            };
            let ago = (today - day).num_days();
            if (0..7).contains(&ago) {
                stats.last_7_days += hours;
            }
            if (0..30).contains(&ago) {
                stats.last_30_days += hours;
            }
            if (first_week..=today).contains(&day) {
                weekly[((day - first_week).num_days() / 7) as usize] += hours;
            }
        }
        let mut top: Vec<_> = series
            .into_iter()
            .filter_map(|(key, (name, n))| Some((name?, key, n)))
            .collect();
        // the key last, so two of one title keep their order
        top.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| (a.0, a.1).cmp(&(b.0, b.1))));
        top.truncate(TOP_SERIES);
        let top: Vec<_> = top
            .into_iter()
            .map(|(name, _, n)| (name.to_string(), n))
            .collect();
        stats.top_series = top;
        stats.weekly = weekly
            .into_iter()
            .enumerate()
            .map(|(week, hours)| {
                let start = first_week + Days::new(week as u64 * 7);
                (start.format("%m-%d").to_string(), hours)
            })
            .collect();
        stats
    }
}

/// The calendar day, in `zone`, of an ISO 8601 timestamp; of a bare date, that date.
fn day_of<Tz: TimeZone>(iso: &str, zone: &Tz) -> Option<NaiveDate> {
    match DateTime::parse_from_rfc3339(iso) {
        Ok(at) => Some(at.with_timezone(zone).date_naive()),
        Err(_) => iso.get(..10)?.parse().ok(),
    }
}

pub(super) fn hours_label(hours: f64) -> String {
    if hours < 1. {
        format!("{} min", (hours * 60.).round())
    } else if hours < 100. {
        format!("{hours:.1} h")
    } else {
        // "4,423 h": tenths are noise at this scale
        let digits = (hours.round() as u64).to_string();
        let mut grouped = String::new();
        for (i, c) in digits.char_indices() {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                grouped.push(',');
            }
            grouped.push(c);
        }
        format!("{grouped} h")
    }
}

#[cfg(test)]
mod tests {
    use chrono::{FixedOffset, NaiveDate, Utc};

    use super::{Item, Kind, WatchStats, day_of, hours_label};

    fn date(iso: &str) -> NaiveDate {
        iso.parse().unwrap()
    }

    #[test]
    fn a_play_near_midnight_belongs_to_the_viewers_day() {
        let at = "2024-03-01T23:30:00.0000000Z";
        let east = FixedOffset::east_opt(3600).unwrap();
        let west = FixedOffset::west_opt(3600).unwrap();
        assert_eq!(day_of(at, &Utc), Some(date("2024-03-01")));
        assert_eq!(day_of(at, &east), Some(date("2024-03-02")));
        assert_eq!(day_of(at, &west), Some(date("2024-03-01")));
        assert_eq!(day_of("2024-03-01", &east), Some(date("2024-03-01")));
        assert_eq!(day_of("soon", &Utc), None);

        // the totals follow: seven days ago in one zone is six in another
        let mut item = Item::default();
        item.run_time_ticks = Some(36_000_000_000);
        item.user_data.last_played_date = Some(at.into());
        let today = date("2024-03-08");
        let last_week = |zone: &FixedOffset| {
            WatchStats::compute(std::slice::from_ref(&item), today, zone).last_7_days
        };
        assert_eq!((last_week(&west), last_week(&east)), (0., 1.));
    }

    #[test]
    fn estimates_count_a_marked_item_once_and_an_unknown_runtime_not_at_all() {
        // marked watched: no plays, no date
        let mut marked = Item::default();
        marked.kind = Kind::Movie;
        marked.run_time_ticks = Some(2 * 36_000_000_000);
        let mut unknown = Item::default();
        unknown.kind = Kind::Movie;
        unknown.user_data.play_count = 3;
        let stats = WatchStats::compute(&[marked, unknown], date("2024-03-31"), &Utc);
        assert_eq!((stats.all_time, stats.movies), (2., 2));
        assert_eq!(stats.last_30_days, 0.);
    }

    #[test]
    fn totals_counts_and_weeks() {
        let today = date("2024-03-31");
        let played = |kind, series: Option<&str>, hours: i64, count, date: &str| {
            let mut item = Item::default();
            item.kind = kind;
            item.series_name = series.map(Into::into);
            item.run_time_ticks = Some(hours * 36_000_000_000);
            item.user_data.play_count = count;
            item.user_data.last_played_date = Some(date.into());
            item
        };
        let items = [
            played(Kind::Movie, None, 2, 2, "2024-03-30"),
            played(Kind::Episode, Some("B"), 1, 1, "2024-03-20"),
            played(Kind::Episode, Some("A"), 1, 1, "2023-01-01"),
            played(Kind::Episode, Some("B"), 1, 1, "2023-01-01"),
        ];
        let stats = WatchStats::compute(&items, today, &Utc);
        assert_eq!(stats.all_time, 7.);
        assert_eq!(stats.last_7_days, 2.);
        assert_eq!(stats.last_30_days, 3.);
        assert_eq!((stats.movies, stats.episodes), (1, 3));
        assert_eq!(
            stats.top_series,
            [("B".to_string(), 2), ("A".to_string(), 1)]
        );
        assert_eq!(stats.weekly.len(), 12);
        assert_eq!(stats.weekly[11].1, 2.);
        assert_eq!(stats.weekly[10].1, 1.);
    }

    #[test]
    fn series_are_told_apart_by_id_not_title() {
        let episode = |id: Option<&str>, name: Option<&str>| {
            let mut item = Item::default();
            item.kind = Kind::Episode;
            item.series_id = id.map(Into::into);
            item.series_name = name.map(Into::into);
            item
        };
        let items = [
            episode(Some("1"), Some("Pilot")),
            episode(Some("2"), Some("Pilot")),
            episode(Some("2"), Some("Pilot")),
            episode(Some("3"), None),
            episode(Some("3"), Some("Renamed")),
            episode(Some("3"), Some("Again")),
            episode(None, Some("Old server")),
            episode(None, None),
        ];
        let stats = WatchStats::compute(&items, date("1970-01-01"), &Utc);
        let top: Vec<_> = (stats.top_series.iter())
            .map(|(name, n)| (name.as_str(), *n))
            .collect();
        assert_eq!(
            top,
            [
                ("Renamed", 3),
                ("Pilot", 2),
                ("Old server", 1),
                ("Pilot", 1)
            ]
        );
    }

    #[test]
    fn hours_labels() {
        assert_eq!(hours_label(0.5), "30 min");
        assert_eq!(hours_label(14.94), "14.9 h");
        assert_eq!(hours_label(100.), "100 h");
        assert_eq!(hours_label(999.6), "1,000 h");
        assert_eq!(hours_label(4423.), "4,423 h");
        assert_eq!(hours_label(1_234_567.), "1,234,567 h");
    }
}
