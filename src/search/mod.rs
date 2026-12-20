//! Word, topic and commit search over the cache (README.md, "Search").

mod snippet;
mod topics;
mod widen;

use std::collections::HashSet;

use anyhow::{Result, bail};

use crate::cache::{self, Cache, Indexed};
use crate::hex;
use crate::search::snippet::snippet;
use crate::search::topics::topic_rows;
use crate::search::widen::{can_widen, holding, widen};

pub struct Query {
    pub words: Vec<String>,
    pub topic: Option<String>,
    pub commit: Option<String>,
    pub limit: usize,
}

/// A word found nowhere, and the close words searched for instead.
pub struct Widening {
    pub word: String,
    pub into: Vec<String>,
}

pub struct Hit {
    pub indexed: Indexed,
    pub snippet: String,
}

pub struct Outcome {
    pub hits: Vec<Hit>,
    pub total: usize,
    pub widened: Vec<Widening>,
    pub topics: Vec<String>,
}

fn is_sha_prefix(word: &str) -> bool {
    (4..=64).contains(&word.len()) && hex::is_hex(word)
}

fn word_rows(cache: &Cache, word: &str) -> Result<HashSet<i64>> {
    if !word.chars().any(char::is_alphanumeric) {
        bail!("{word:?} has no letters or digits to look for");
    }
    let mut found = cache::rows_with_word(cache, word)?;
    if is_sha_prefix(word) {
        found.extend(cache::rows_with_sha(cache, word)?);
    }
    Ok(found)
}

pub fn run(cache: &Cache, query: &Query) -> Result<Outcome> {
    let mut sets: Vec<HashSet<i64>> = Vec::new();
    let mut terms: Vec<String> = Vec::new();
    let mut shas: Vec<String> = Vec::new();
    let mut widened = Vec::new();
    for word in query
        .words
        .iter()
        .map(|word| word.trim())
        .filter(|word| !word.is_empty())
    {
        if is_sha_prefix(word) {
            shas.push(word.to_string());
        }
        let mut found = word_rows(cache, word)?;
        let mut used = vec![word.to_string()];
        if can_widen(word) {
            let inside = holding(cache, word)?;
            found.extend(cache::rows_with_any_word(cache, &inside)?);
            used.extend(inside);
        }
        if found.is_empty() && can_widen(word) {
            let into = widen(cache, word)?;
            for candidate in &into {
                found.extend(cache::rows_with_word(cache, candidate)?);
            }
            if !into.is_empty() {
                used = into.clone();
                widened.push(Widening {
                    word: word.to_string(),
                    into,
                });
            }
        }
        terms.extend(used);
        sets.push(found);
    }
    let mut topics = Vec::new();
    if let Some(topic) = &query.topic {
        let (found, names) = topic_rows(cache, topic)?;
        topics = names;
        sets.push(found);
    }
    if let Some(commit) = &query.commit {
        if !is_sha_prefix(commit) {
            bail!("--commit takes 4 to 64 hex digits of a SHA: {commit:?}");
        }
        sets.push(cache::rows_with_sha(cache, commit)?);
        shas.push(commit.clone());
    }
    if sets.is_empty() {
        bail!("give words to look for, --topic or --commit (or --topics to list topics)");
    }
    let mut found = sets.remove(0);
    for set in sets {
        found.retain(|rowid| set.contains(rowid));
    }
    let hits = cache::rank(cache, &found, &terms, &shas, query.limit)?
        .into_iter()
        .map(|rowid| {
            let indexed = cache::by_rowid(cache, rowid)?;
            let snippet = snippet(&indexed.entry.body, &terms);
            Ok(Hit { indexed, snippet })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(Outcome {
        hits,
        total: found.len(),
        widened,
        topics,
    })
}
