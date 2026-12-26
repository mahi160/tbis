//! The watch stats themselves, and the date and duration helpers behind them.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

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
    /// `today` in days since 1970-01-01 (UTC).
    pub(super) fn compute(items: &[Item], today: i64) -> Self {
        let mut stats = Self::default();
        let first_week = today - WEEKS * 7 + 1;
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
                .and_then(days_from_iso)
            else {
                continue;
            };
            let ago = today - day;
            if (0..7).contains(&ago) {
                stats.last_7_days += hours;
            }
            if (0..30).contains(&ago) {
                stats.last_30_days += hours;
            }
            if (first_week..=today).contains(&day) {
                weekly[((day - first_week) / 7) as usize] += hours;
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
                let (_, month, day) = civil_from_days(first_week + week as i64 * 7);
                (format!("{month:02}-{day:02}"), hours)
            })
            .collect();
        stats
    }
}

/// Days since 1970-01-01 for the `YYYY-MM-DD` start of an ISO 8601 timestamp.
fn days_from_iso(iso: &str) -> Option<i64> {
    let year: i64 = iso.get(0..4)?.parse().ok()?;
    let month: i64 = iso.get(5..7)?.parse().ok()?;
    let day: i64 = iso.get(8..10)?.parse().ok()?;
    // Howard Hinnant's days_from_civil
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((month + 9) % 12) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some(era * 146_097 + doe - 719_468)
}

/// (year, month, day) for days since 1970-01-01; inverse of [`days_from_iso`].
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub(super) fn today() -> i64 {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    (secs / 86_400) as i64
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
    use super::{Item, Kind, WatchStats, civil_from_days, days_from_iso, hours_label};

    #[test]
    fn dates_round_trip() {
        let day = days_from_iso("2024-03-01T12:00:00.0000000Z").unwrap();
        assert_eq!(civil_from_days(day), (2024, 3, 1));
        assert_eq!(days_from_iso("1970-01-01"), Some(0));
    }

    #[test]
    fn totals_counts_and_weeks() {
        let today = days_from_iso("2024-03-31").unwrap();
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
        let stats = WatchStats::compute(&items, today);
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
        let stats = WatchStats::compute(&items, 0);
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
