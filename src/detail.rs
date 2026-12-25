//! Runtime rounding and labels, shared by the detail pages and Home.

const TICKS_PER_MINUTE: i64 = 600_000_000;

/// Ticks rounded to the nearest minute; shared rounding for every runtime display.
pub fn minutes(ticks: i64) -> i64 {
    (ticks + TICKS_PER_MINUTE / 2) / TICKS_PER_MINUTE
}

/// `1h 23m`, rounded to the nearest minute.
pub fn runtime_label(ticks: i64) -> String {
    let minutes = minutes(ticks);
    format!("{}h {:02}m", minutes / 60, minutes % 60)
}
