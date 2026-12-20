//! Widening a word through the journal's own vocabulary: the longer words that hold it, and
//! for a word found nowhere, close words (typos).

use anyhow::Result;

use crate::cache::{self, Cache};
use crate::text::words;

/// How many vocabulary words holding a word are searched with it, the most used first.
const HOLDING_KEEP: i64 = 200;

/// How close a vocabulary word must be to stand in for a word found nowhere.
const WIDEN_SIMILARITY: f64 = 0.75;

const WIDEN_CANDIDATES: i64 = 200;

const WIDEN_KEEP: usize = 3;

pub fn can_widen(word: &str) -> bool {
    word.chars().any(char::is_alphabetic) && words(word).next().is_some()
}

/// Vocabulary words holding the word past their start (`hook` in webhook), which its prefix match misses.
pub fn holding(cache: &Cache, word: &str) -> Result<Vec<String>> {
    cache::vocabulary_containing(cache, &word.to_lowercase(), HOLDING_KEEP)
}

/// Close words from the journal's vocabulary: trigram candidates, kept by edit similarity.
pub fn widen(cache: &Cache, word: &str) -> Result<Vec<String>> {
    let lower = word.to_lowercase();
    let mut close: Vec<(f64, i64, String)> = Vec::new();
    for (candidate, uses) in cache::vocabulary_near(cache, &lower, WIDEN_CANDIDATES)? {
        let similarity = strsim::normalized_damerau_levenshtein(&lower, &candidate);
        if similarity >= WIDEN_SIMILARITY && candidate != lower {
            close.push((similarity, uses, candidate));
        }
    }
    close.sort_by(|left, right| right.0.total_cmp(&left.0).then(right.1.cmp(&left.1)));
    Ok(close
        .into_iter()
        .take(WIDEN_KEEP)
        .map(|(_, _, word)| word)
        .collect())
}
