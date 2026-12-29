//! Bringing the cache level with the part files on disk.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::Result;
use rayon::prelude::*;
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

use crate::cache::Cache;
use crate::cache::scan::{self, Stamp};
use crate::hex;
use crate::repo::paths;
use crate::store::{self, PartContents};
use crate::text::{index_text, words};

/// A folder changed this recently may change again within the file system's clock tick.
const SETTLE: Duration = Duration::from_secs(2);

fn now_nanos() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
        })
}

fn known_folders(connection: &Connection) -> Result<HashMap<String, i64>> {
    let mut statement = connection.prepare_cached("SELECT name, mtime FROM folders")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// The manifest rows of one machine folder: `machine/` up to, not including, `machine0` (`'/' + 1`).
fn known_files(connection: &Connection, machine: &str) -> Result<HashMap<String, (i64, i64)>> {
    let mut statement = connection
        .prepare_cached("SELECT path, size, mtime FROM files WHERE path >= ?1 AND path < ?2")?;
    let rows = statement.query_map(
        params![format!("{machine}/"), format!("{machine}0")],
        |row| Ok((row.get(0)?, (row.get(1)?, row.get(2)?))),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Writes the entries of the files that changed, and forgets the files that went.
fn write_changes(
    transaction: &Transaction,
    gone: &[String],
    loaded: Vec<(Stamp, Result<PartContents>)>,
) -> Result<bool> {
    let mut complete = true;
    let mut forget_entries = transaction
        .prepare_cached("DELETE FROM entries WHERE file = ?1 RETURNING title, body, topics")?;
    let mut forget_file = transaction.prepare_cached("DELETE FROM files WHERE path = ?1")?;
    let mut insert_entry = transaction.prepare_cached(
        "INSERT INTO entries (id, file, machine, created_at, day, agent, model, session, branch, head, kind, title, body, topics, commits)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)
         ON CONFLICT (id) DO NOTHING",
    )?;
    let mut index_entry = transaction
        .prepare_cached("INSERT INTO fts (rowid, title, topics, body) VALUES (?1, ?2, ?3, ?4)")?;
    let mut insert_topic =
        transaction.prepare_cached("INSERT INTO topics (entry, topic) VALUES (?1, ?2)")?;
    let mut insert_commit =
        transaction.prepare_cached("INSERT INTO commits (entry, sha) VALUES (?1, ?2)")?;
    let mut remember_file =
        transaction.prepare_cached("INSERT INTO files (path, size, mtime) VALUES (?1, ?2, ?3)")?;
    let mut unsee_folder =
        transaction.prepare_cached("UPDATE folders SET mtime = 0 WHERE name = ?1")?;
    let mut word_uses: HashMap<String, i64> = HashMap::new();
    for path in gone {
        let mut removed = forget_entries.query([path])?;
        while let Some(row) = removed.next()? {
            for index in 0..3 {
                for word in words(row.get_ref(index)?.as_str()?) {
                    *word_uses.entry(word).or_default() -= 1;
                }
            }
        }
        forget_file.execute([path])?;
    }
    for (stamp, result) in loaded {
        let folder = stamp.path.split('/').next().unwrap_or_default();
        let (entries, machines) = match result {
            Ok(part) => part,
            Err(error) => {
                // Left out of the manifest and its folder stored as unseen, so the next run tries it again.
                eprintln!("skipping .journal/db/{}: {error:#}", stamp.path);
                complete = false;
                unsee_folder.execute([folder])?;
                continue;
            }
        };
        let mut size = stamp.size;
        for entry in &entries {
            let topics = entry.topics.join("\n");
            let inserted = insert_entry.execute(params![
                entry.id,
                stamp.path,
                machines.get(&entry.id).map_or(folder, String::as_str),
                entry.created_at,
                entry.day,
                entry.agent,
                entry.model,
                entry.session,
                entry.branch,
                entry.head,
                entry.kind,
                entry.title,
                entry.body,
                topics,
                entry.commits.join(" "),
            ])?;
            if inserted == 0 {
                // Retry this copy if the other branch's copy disappears. Keep the path
                // in the manifest so its own unique entries can still be removed.
                size = -1;
                unsee_folder.execute([folder])?;
                eprintln!(
                    "entry {} in .journal/db/{} is also in another file; showing one",
                    hex::short(&entry.id),
                    stamp.path
                );
                continue;
            }
            let rowid = transaction.last_insert_rowid();
            index_entry.execute(params![
                rowid,
                index_text(&entry.title),
                index_text(&topics),
                index_text(&entry.body)
            ])?;
            for topic in &entry.topics {
                insert_topic.execute(params![rowid, topic])?;
            }
            for sha in &entry.commits {
                insert_commit.execute(params![rowid, sha])?;
            }
            for text in [&entry.title, &entry.body].into_iter().chain(&entry.topics) {
                for word in words(text) {
                    *word_uses.entry(word).or_default() += 1;
                }
            }
        }
        remember_file.execute(params![stamp.path, size, stamp.mtime])?;
    }
    let mut count_word = transaction.prepare_cached(
        "INSERT INTO words (word, uses) VALUES (?1, ?2)
         ON CONFLICT (word) DO UPDATE SET uses = uses + excluded.uses",
    )?;
    for (word, uses) in word_uses {
        if uses != 0 {
            count_word.execute(params![word, uses])?;
        }
    }
    if !gone.is_empty() {
        transaction.execute("DELETE FROM words WHERE uses = 0", [])?;
    }
    Ok(complete)
}

/// Re-reads only machine folders whose modification time moved: adding, removing or
/// writing a part (SQLite creates and deletes its journal file beside it) all move it.
pub fn run(cache: &mut Cache, root: &Path) -> Result<()> {
    let folders = scan::machine_folders(root)?;
    let known = known_folders(&cache.connection)?;
    let level = folders.len() == known.len()
        && folders
            .iter()
            .all(|(name, mtime)| known.get(name) == Some(mtime));
    if level {
        return Ok(());
    }
    let transaction = cache
        .connection
        .transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another process may have synced while this one waited for the lock.
    let known = known_folders(&transaction)?;
    let present: HashSet<&str> = folders.iter().map(|(name, _)| name.as_str()).collect();
    let mut gone_files: Vec<String> = Vec::new();
    for name in known.keys().filter(|name| !present.contains(name.as_str())) {
        gone_files.extend(known_files(&transaction, name)?.into_keys());
        transaction.execute("DELETE FROM folders WHERE name = ?1", [name])?;
    }
    let mut changed: Vec<Stamp> = Vec::new();
    let settled_before = now_nanos() - i64::try_from(SETTLE.as_nanos()).unwrap_or(i64::MAX);
    for (name, mtime) in &folders {
        if known.get(name) == Some(mtime) {
            continue;
        }
        let on_disk = scan::scan_folder(root, name)?;
        let mut files = known_files(&transaction, name)?;
        for stamp in on_disk {
            if files.get(&stamp.path) == Some(&(stamp.size, stamp.mtime)) {
                files.remove(&stamp.path);
            } else {
                changed.push(stamp);
            }
        }
        // Remove old copies of changed files before indexing any new copies.
        gone_files.extend(files.into_keys());
        // A folder still settling is stored as unseen, so the next run looks again.
        let remembered = if *mtime < settled_before { *mtime } else { 0 };
        transaction.execute(
            "INSERT INTO folders (name, mtime) VALUES (?1, ?2) ON CONFLICT (name) DO UPDATE SET mtime = excluded.mtime",
            params![name, remembered],
        )?;
    }
    let db = paths::db_dir(root);
    let loaded: Vec<(Stamp, Result<PartContents>)> = changed
        .into_par_iter()
        .map(|stamp| {
            let part = store::read_part_with_machines(&db.join(&stamp.path));
            (stamp, part)
        })
        .collect();
    cache.complete = write_changes(&transaction, &gone_files, loaded)?;
    transaction.commit()?;
    Ok(())
}
