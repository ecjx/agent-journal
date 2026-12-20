//! Entries by day, session, id prefix or row, and the topics in use.

use anyhow::{Context, Result, bail};
use rusqlite::{Row, params};

use crate::cache::{Cache, Indexed};
use crate::entry::Entry;
use crate::hex;

const SELECT_ENTRY: &str = "SELECT rowid, machine, file, id, created_at, day, agent, model, session, branch, head, kind, title, body, topics, commits FROM entries";

fn read_indexed(row: &Row) -> rusqlite::Result<Indexed> {
    let topics: String = row.get(14)?;
    let commits: String = row.get(15)?;
    Ok(Indexed {
        rowid: row.get(0)?,
        machine: row.get(1)?,
        file: row.get(2)?,
        entry: Entry {
            id: row.get(3)?,
            created_at: row.get(4)?,
            day: row.get(5)?,
            agent: row.get(6)?,
            model: row.get(7)?,
            session: row.get(8)?,
            branch: row.get(9)?,
            head: row.get(10)?,
            kind: row.get(11)?,
            title: row.get(12)?,
            body: row.get(13)?,
            topics: topics.lines().map(str::to_string).collect(),
            commits: commits.split_whitespace().map(str::to_string).collect(),
        },
    })
}

fn query(
    cache: &Cache,
    condition: &str,
    parameters: impl rusqlite::Params,
) -> Result<Vec<Indexed>> {
    let mut statement = cache
        .connection
        .prepare_cached(&format!("{SELECT_ENTRY} {condition}"))?;
    let rows = statement.query_map(parameters, read_indexed)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

pub fn by_day(cache: &Cache, day: &str) -> Result<Vec<Indexed>> {
    query(cache, "WHERE day = ?1 ORDER BY created_at, id", [day])
}

pub fn by_session(cache: &Cache, session: &str) -> Result<Vec<Indexed>> {
    query(
        cache,
        "WHERE session = ?1 ORDER BY created_at, id",
        [session],
    )
}

/// Entries whose id starts with a prefix; at most `limit`.
pub fn by_id_prefix(cache: &Cache, prefix: &str, limit: usize) -> Result<Vec<Indexed>> {
    let prefix = prefix.to_ascii_lowercase();
    if prefix.is_empty() || !hex::is_hex(&prefix) {
        bail!("an entry id is hex digits: {prefix:?}");
    }
    let (start, end) = hex::prefix_range(&prefix);
    query(
        cache,
        "WHERE id >= ?1 AND id < ?2 ORDER BY created_at, id LIMIT ?3",
        params![start, end, i64::try_from(limit).unwrap_or(i64::MAX)],
    )
}

pub fn by_rowid(cache: &Cache, rowid: i64) -> Result<Indexed> {
    let mut found = query(cache, "WHERE rowid = ?1", [rowid])?;
    found
        .pop()
        .with_context(|| format!("no entry at row {rowid}"))
}

/// Topics with how many entries carry each, most used first.
pub fn topic_counts(cache: &Cache) -> Result<Vec<(String, i64)>> {
    let mut statement = cache.connection.prepare_cached(
        "SELECT topic, count(*) AS uses FROM topics GROUP BY topic ORDER BY uses DESC, topic",
    )?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}
