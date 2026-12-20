//! Opening the cache: created on first use, rebuilt when it is from another version or damaged.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use rusqlite::{Connection, ErrorCode};

use crate::cache::{Cache, sync};
use crate::repo::paths;
use crate::sqlite;

const CACHE_VERSION: i64 = 2;

/// Pages the cache keeps in memory while it indexes, in KiB.
const CACHE_KIB: i64 = 64 * 1024;

const SCHEMA: &str = "
CREATE TABLE folders (name TEXT PRIMARY KEY NOT NULL, mtime INTEGER NOT NULL) WITHOUT ROWID;
CREATE TABLE files (
    path TEXT PRIMARY KEY NOT NULL,
    size INTEGER NOT NULL,
    mtime INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE entries (
    rowid INTEGER PRIMARY KEY,
    id TEXT NOT NULL UNIQUE,
    file TEXT NOT NULL,
    machine TEXT NOT NULL,
    created_at TEXT NOT NULL,
    day TEXT NOT NULL,
    agent TEXT NOT NULL,
    model TEXT,
    session TEXT NOT NULL,
    branch TEXT,
    head TEXT,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL,
    topics TEXT NOT NULL,
    commits TEXT NOT NULL
);
CREATE INDEX entries_file ON entries (file);
CREATE INDEX entries_day ON entries (day, created_at);
CREATE INDEX entries_session ON entries (session, created_at);
CREATE INDEX entries_head ON entries (head);
CREATE TABLE topics (entry INTEGER NOT NULL, topic TEXT NOT NULL);
CREATE INDEX topics_topic ON topics (topic);
CREATE INDEX topics_entry ON topics (entry);
CREATE TABLE commits (entry INTEGER NOT NULL, sha TEXT NOT NULL);
CREATE INDEX commits_sha ON commits (sha);
CREATE INDEX commits_entry ON commits (entry);
CREATE VIRTUAL TABLE fts USING fts5 (
    title, topics, body,
    content = '', contentless_delete = 1, tokenize = 'unicode61 remove_diacritics 2'
);
CREATE TRIGGER entries_forgotten AFTER DELETE ON entries BEGIN
    DELETE FROM fts WHERE rowid = old.rowid;
    DELETE FROM topics WHERE entry = old.rowid;
    DELETE FROM commits WHERE entry = old.rowid;
END;
CREATE TABLE words (rowid INTEGER PRIMARY KEY, word TEXT NOT NULL UNIQUE, uses INTEGER NOT NULL);
CREATE VIRTUAL TABLE words_fts USING fts5 (
    word, content = 'words', content_rowid = 'rowid', tokenize = 'trigram'
);
CREATE TRIGGER words_indexed AFTER INSERT ON words BEGIN
    INSERT INTO words_fts (rowid, word) VALUES (new.rowid, new.word);
END;
CREATE TRIGGER words_forgotten AFTER DELETE ON words BEGIN
    INSERT INTO words_fts (words_fts, rowid, word) VALUES ('delete', old.rowid, old.word);
END;
";

fn remove_cache_files(path: &Path) -> Result<()> {
    let name = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    for suffix in ["", "-wal", "-shm"] {
        let file = path.with_file_name(format!("{name}{suffix}"));
        match fs::remove_file(&file) {
            Ok(()) => {}
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(error) => {
                return Err(error).with_context(|| format!("cannot remove {}", file.display()));
            }
        }
    }
    Ok(())
}

fn open_current(path: &Path) -> Result<Connection> {
    let mut connection = sqlite::open_to_write(path)?;
    let version = sqlite::version(&connection)?;
    if version != CACHE_VERSION {
        if version != 0 {
            drop(connection);
            remove_cache_files(path)?;
            connection = sqlite::open_to_write(path)?;
        }
        connection.execute_batch("PRAGMA journal_mode = WAL;")?;
        sqlite::create_schema(&mut connection, SCHEMA, CACHE_VERSION)?;
    }
    // Derived data: losing the last transaction to a power cut only costs a re-sync.
    connection.pragma_update(None, "synchronous", "NORMAL")?;
    connection.pragma_update(None, "cache_size", -CACHE_KIB)?;
    connection.pragma_update(None, "temp_store", "MEMORY")?;
    Ok(connection)
}

/// Opens the index and brings it level with the part files on disk.
pub fn open(root: &Path) -> Result<Cache> {
    with_cache(root, Ok)
}

/// Corruption can first surface while syncing or querying. Retry only reads of the derived index.
pub fn with_cache<T>(root: &Path, query: impl Fn(Cache) -> Result<T>) -> Result<T> {
    let path = paths::cache_file(root);
    let read = || {
        let mut cache = Cache {
            connection: open_current(&path)?,
            complete: true,
        };
        sync::run(&mut cache, root)?;
        query(cache)
    };
    match read() {
        Err(error)
            if matches!(
                error
                    .downcast_ref::<rusqlite::Error>()
                    .and_then(rusqlite::Error::sqlite_error_code),
                Some(ErrorCode::DatabaseCorrupt | ErrorCode::NotADatabase)
            ) =>
        {
            eprintln!("rebuilding damaged journal cache: {error:#}");
            remove_cache_files(&path)?;
            read()
        }
        result => result,
    }
}
