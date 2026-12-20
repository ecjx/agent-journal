//! The times an entry records: `created_at` in UTC to the millisecond, `day` as the writer's local date.

use anyhow::{Context, Result};
use chrono::{DateTime, Local, NaiveDate, Utc};

const DAY_FORMAT: &str = "%Y-%m-%d";

/// The UTC time an entry records, to the millisecond so entries of one second keep their order.
pub fn timestamp(time: DateTime<Utc>) -> String {
    time.format("%Y-%m-%dT%H:%M:%S%.3fZ").to_string()
}

/// The writer's local date of a moment, as an entry's `day`.
pub fn local_day(time: DateTime<Utc>) -> String {
    day(time.with_timezone(&Local).date_naive())
}

pub fn day(date: NaiveDate) -> String {
    date.format(DAY_FORMAT).to_string()
}

pub fn parse_day(text: &str) -> Result<NaiveDate> {
    NaiveDate::parse_from_str(text, DAY_FORMAT)
        .with_context(|| format!("a day is YYYY-MM-DD: {text:?}"))
}
