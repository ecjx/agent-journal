//! The queries search is made of: entries by word, SHA or topic, close vocabulary words, and the ranking.

use std::collections::HashSet;

use anyhow::Result;
use rusqlite::{Connection, params};

use crate::cache::Cache;
use crate::hex;
use crate::text::{index_text, trigrams};

/// bm25 weights of the indexed columns: title, topics, body.
const RANK: &str = "bm25(fts, 5.0, 3.0, 1.0)";

fn phrase(text: &str) -> String {
    format!("\"{}\"", text.replace('"', "\"\""))
}

/// A word as an index query: its tokens in order, the last one a prefix (`tornado` finds `tornadoes`).
fn prefix_query(word: &str) -> String {
    format!("{}*", phrase(&index_text(word)))
}

fn rows(
    connection: &Connection,
    sql: &str,
    parameters: impl rusqlite::Params,
) -> Result<HashSet<i64>> {
    let mut statement = connection.prepare_cached(sql)?;
    let found = statement.query_map(parameters, |row| row.get(0))?;
    Ok(found.collect::<rusqlite::Result<_>>()?)
}

pub fn rows_with_word(cache: &Cache, word: &str) -> Result<HashSet<i64>> {
    rows(
        &cache.connection,
        "SELECT rowid FROM fts WHERE fts MATCH ?1",
        [prefix_query(word)],
    )
}

pub fn rows_with_sha(cache: &Cache, prefix: &str) -> Result<HashSet<i64>> {
    let (start, end) = hex::prefix_range(prefix);
    rows(
        &cache.connection,
        "SELECT entry FROM commits WHERE sha >= ?1 AND sha < ?2
         UNION SELECT rowid FROM entries WHERE head >= ?1 AND head < ?2",
        params![start, end],
    )
}

/// Vocabulary words sharing trigrams with a word, best bm25 first, with how many times each is used.
pub fn vocabulary_near(cache: &Cache, word: &str, limit: i64) -> Result<Vec<(String, i64)>> {
    let grams = trigrams(word);
    if grams.is_empty() {
        return Ok(Vec::new());
    }
    let expression = grams
        .iter()
        .map(|gram| phrase(gram))
        .collect::<Vec<_>>()
        .join(" OR ");
    let mut statement = cache.connection.prepare_cached(
        "SELECT words.word, words.uses FROM words_fts JOIN words ON words.rowid = words_fts.rowid
         WHERE words_fts MATCH ?1 ORDER BY bm25(words_fts) LIMIT ?2",
    )?;
    let candidates = statement.query_map(params![expression, limit], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
    })?;
    Ok(candidates.collect::<rusqlite::Result<_>>()?)
}

/// Vocabulary words that hold `word` past their first letter, which a prefix match misses; the most used first.
pub fn vocabulary_containing(cache: &Cache, word: &str, limit: i64) -> Result<Vec<String>> {
    let mut statement = cache.connection.prepare_cached(
        "SELECT words.word FROM words_fts JOIN words ON words.rowid = words_fts.rowid
         WHERE words_fts MATCH ?1 AND instr(words.word, ?2) > 1
         ORDER BY words.uses DESC, words.word LIMIT ?3",
    )?;
    let holding = statement.query_map(params![phrase(word), word, limit], |row| row.get(0))?;
    Ok(holding.collect::<rusqlite::Result<_>>()?)
}

/// Entries holding any of the words, each as a prefix, in one query.
pub fn rows_with_any_word(cache: &Cache, words: &[String]) -> Result<HashSet<i64>> {
    if words.is_empty() {
        return Ok(HashSet::new());
    }
    let expression = words
        .iter()
        .map(|word| prefix_query(word))
        .collect::<Vec<_>>()
        .join(" OR ");
    rows(
        &cache.connection,
        "SELECT rowid FROM fts WHERE fts MATCH ?1",
        [expression],
    )
}

pub fn topics(cache: &Cache) -> Result<Vec<String>> {
    let mut statement = cache
        .connection
        .prepare_cached("SELECT DISTINCT topic FROM topics ORDER BY topic")?;
    let topics = statement.query_map([], |row| row.get::<_, String>(0))?;
    Ok(topics.collect::<rusqlite::Result<_>>()?)
}

pub fn rows_with_topic(cache: &Cache, topic: &str) -> Result<HashSet<i64>> {
    rows(
        &cache.connection,
        "SELECT entry FROM topics WHERE topic = ?1",
        [topic],
    )
}

/// Appends rows not yet ranked, up to the limit.
fn fill(
    ranked: &mut Vec<i64>,
    seen: &mut HashSet<i64>,
    rows: impl IntoIterator<Item = rusqlite::Result<i64>>,
    limit: usize,
) -> Result<()> {
    for rowid in rows {
        if ranked.len() == limit {
            break;
        }
        let rowid = rowid?;
        if seen.insert(rowid) {
            ranked.push(rowid);
        }
    }
    Ok(())
}

/// The found rows in rank order: bm25 over the words, then entries naming a searched SHA, then the rest.
pub fn rank(
    cache: &Cache,
    found: &HashSet<i64>,
    words: &[String],
    shas: &[String],
    limit: usize,
) -> Result<Vec<i64>> {
    if found.is_empty() || limit == 0 {
        return Ok(Vec::new());
    }
    let mut phrases: Vec<String> = Vec::new();
    for word in words {
        let query_term = prefix_query(word);
        if !phrases.contains(&query_term) {
            phrases.push(query_term);
        }
    }
    let transaction = cache.connection.unchecked_transaction()?;
    transaction.execute_batch(
        "CREATE TEMP TABLE IF NOT EXISTS hits (rowid INTEGER PRIMARY KEY); DELETE FROM temp.hits;",
    )?;
    {
        let mut insert = transaction.prepare_cached("INSERT INTO temp.hits (rowid) VALUES (?1)")?;
        for rowid in found {
            insert.execute([rowid])?;
        }
    }
    let mut ranked: Vec<i64> = Vec::new();
    let mut seen: HashSet<i64> = HashSet::new();
    if !phrases.is_empty() {
        // The index drives and the hits are probed: `rowid IN (...)` would rerun the match per row.
        let mut statement = transaction.prepare(&format!(
            "SELECT fts.rowid FROM fts CROSS JOIN temp.hits ON temp.hits.rowid = fts.rowid
             WHERE fts MATCH ?1 ORDER BY {RANK} LIMIT ?2"
        ))?;
        let limit_value = i64::try_from(limit).unwrap_or(i64::MAX);
        let rows =
            statement.query_map(params![phrases.join(" OR "), limit_value], |row| row.get(0))?;
        fill(&mut ranked, &mut seen, rows, limit)?;
    }
    for sha in shas {
        let (start, end) = hex::prefix_range(sha);
        let mut statement = transaction.prepare_cached(
            "SELECT commits.entry FROM commits
             JOIN temp.hits ON temp.hits.rowid = commits.entry
             JOIN entries ON entries.rowid = commits.entry
             WHERE commits.sha >= ?1 AND commits.sha < ?2 ORDER BY entries.created_at DESC",
        )?;
        let rows = statement.query_map(params![start, end], |row| row.get(0))?;
        fill(&mut ranked, &mut seen, rows, limit)?;
    }
    let mut statement = transaction.prepare_cached(
        "SELECT entries.rowid FROM entries JOIN temp.hits ON temp.hits.rowid = entries.rowid
         ORDER BY entries.created_at DESC",
    )?;
    let rows = statement.query_map([], |row| row.get(0))?;
    fill(&mut ranked, &mut seen, rows, limit)?;
    drop(statement);
    transaction.commit()?;
    Ok(ranked)
}
