//! `--topic`: the topics equal to, containing or close to the one asked for.

use std::collections::HashSet;

use anyhow::Result;

use crate::cache::{self, Cache};
use crate::entry::normalize_topic;

/// How close a topic must be to `--topic` to count as a match.
const TOPIC_SIMILARITY: f64 = 0.85;

/// Entries carrying a topic equal to, containing, or close to the one asked for.
pub fn topic_rows(cache: &Cache, wanted: &str) -> Result<(HashSet<i64>, Vec<String>)> {
    let wanted = normalize_topic(wanted);
    let mut names = Vec::new();
    for topic in cache::topics(cache)? {
        if topic.contains(&wanted) || strsim::jaro_winkler(&topic, &wanted) >= TOPIC_SIMILARITY {
            names.push(topic);
        }
    }
    let mut found = HashSet::new();
    for name in &names {
        found.extend(cache::rows_with_topic(cache, name)?);
    }
    Ok((found, names))
}
