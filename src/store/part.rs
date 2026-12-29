//! One part file: opened to read or to append, and the single write path into it.

use std::collections::HashMap;
use std::path::Path;

use anyhow::{Result, bail};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior, params};

use crate::entry::{Entry, validate};
use crate::sqlite;
use crate::store::schema::{
    MACHINES_SCHEMA, PAGE_SIZE, REPLACEMENT_GUARDS, SCHEMA, SCHEMA_VERSION,
};

/// The machine each entry of a merged part was written on, by entry id.
pub type Machines = HashMap<String, String>;

/// A part's entries, and the machines it names for them.
pub type PartContents = (Vec<Entry>, Machines);

fn is_blank(connection: &Connection) -> Result<bool> {
    let objects: i64 =
        connection.query_row("SELECT count(*) FROM sqlite_schema", [], |row| row.get(0))?;
    Ok(objects == 0)
}

/// Opens a part to read; an empty file, a creation cut short, reads as no entries.
fn open_to_read(path: &Path) -> Result<Option<Connection>> {
    let connection = sqlite::open(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    match sqlite::version(&connection)? {
        SCHEMA_VERSION => Ok(Some(connection)),
        0 if is_blank(&connection)? => Ok(None),
        0 => bail!("{} is not a journal file", path.display()),
        version => bail!(
            "{} has journal schema {version}; this tool reads {SCHEMA_VERSION}",
            path.display()
        ),
    }
}

pub(super) fn has_entry(path: &Path, session: &str, agent: &str) -> Result<bool> {
    let Some(connection) = open_to_read(path)? else {
        return Ok(false);
    };
    Ok(connection
        .prepare("SELECT 1 FROM entries WHERE session = ?1 AND agent = ?2")?
        .exists([session, agent])?)
}

// Different session ids can have the same file-safe spelling.
pub(super) fn belongs_to(path: &Path, session: &str) -> Result<bool> {
    let Some(connection) = open_to_read(path)? else {
        return Ok(true);
    };
    Ok(!connection
        .prepare("SELECT 1 FROM entries WHERE session <> ?1")?
        .exists([session])?)
}

/// Opens a part to append to, creating it with the schema if it is new.
pub(super) fn open_to_append(path: &Path) -> Result<Connection> {
    let mut connection = sqlite::open_to_write(path)?;
    match sqlite::version(&connection)? {
        SCHEMA_VERSION => {}
        0 if is_blank(&connection)? => initialize(&mut connection)?,
        0 => bail!("{} is not a journal file", path.display()),
        version => bail!(
            "{} has journal schema {version}; this tool writes {SCHEMA_VERSION}",
            path.display()
        ),
    }
    Ok(connection)
}

fn initialize(connection: &mut Connection) -> Result<()> {
    // Small pages keep a session's file a few KB; the size is fixed by the first write.
    connection.pragma_update(None, "page_size", PAGE_SIZE)?;
    sqlite::create_schema(connection, SCHEMA, SCHEMA_VERSION)
}

/// Appends entries in one transaction.
pub(super) fn append(connection: &mut Connection, entries: &[Entry]) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    insert(&transaction, entries)?;
    transaction.commit()?;
    Ok(())
}

/// Fills a new merged part with entries and their machines in one transaction.
pub(super) fn append_merged(
    connection: &mut Connection,
    entries: &[Entry],
    machines: &Machines,
) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    insert(&transaction, entries)?;
    transaction.execute_batch(MACHINES_SCHEMA)?;
    {
        let mut insert_machine = transaction
            .prepare("INSERT INTO entry_machines (entry_id, machine) VALUES (?1, ?2)")?;
        for (id, machine) in machines {
            insert_machine.execute([id, machine])?;
        }
    }
    transaction.commit()?;
    Ok(())
}

/// The single write path into a part's entries.
fn insert(transaction: &Transaction, entries: &[Entry]) -> Result<()> {
    for entry in entries {
        validate(entry)?;
    }
    // Existing uncommitted parts can predate the replacement guards.
    transaction.execute_batch(REPLACEMENT_GUARDS)?;
    {
        let mut insert_entry = transaction.prepare_cached(
            "INSERT INTO entries (id, created_at, day, agent, model, session, branch, head, kind, title, body)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
        )?;
        let mut insert_topic = transaction
            .prepare_cached("INSERT INTO entry_topics (entry_id, topic) VALUES (?1, ?2)")?;
        let mut insert_commit = transaction
            .prepare_cached("INSERT INTO entry_commits (entry_id, sha) VALUES (?1, ?2)")?;
        for entry in entries {
            insert_entry.execute(params![
                entry.id,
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
            ])?;
            for topic in &entry.topics {
                insert_topic.execute(params![entry.id, topic])?;
            }
            for sha in &entry.commits {
                insert_commit.execute(params![entry.id, sha])?;
            }
        }
    }
    Ok(())
}

fn read_machines(connection: &Connection) -> Result<Machines> {
    if !connection.table_exists(None, "entry_machines")? {
        return Ok(Machines::new());
    }
    let mut statement = connection.prepare("SELECT entry_id, machine FROM entry_machines")?;
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn read_entries(connection: &Connection) -> Result<Vec<Entry>> {
    let mut topics: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement =
        connection.prepare("SELECT entry_id, topic FROM entry_topics ORDER BY rowid")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))?;
    for row in rows {
        let (id, topic) = row?;
        topics.entry(id).or_default().push(topic);
    }
    let mut commits: HashMap<String, Vec<String>> = HashMap::new();
    let mut statement =
        connection.prepare("SELECT entry_id, sha FROM entry_commits ORDER BY rowid")?;
    let rows = statement.query_map([], |row| Ok((row.get::<_, String>(0)?, row.get(1)?)))?;
    for row in rows {
        let (id, sha) = row?;
        commits.entry(id).or_default().push(sha);
    }
    let mut statement = connection.prepare(
        "SELECT id, created_at, day, agent, model, session, branch, head, kind, title, body
         FROM entries ORDER BY created_at, id",
    )?;
    let rows = statement.query_map([], |row| {
        let id: String = row.get(0)?;
        Ok(Entry {
            topics: topics.remove(&id).unwrap_or_default(),
            commits: commits.remove(&id).unwrap_or_default(),
            id,
            created_at: row.get(1)?,
            day: row.get(2)?,
            agent: row.get(3)?,
            model: row.get(4)?,
            session: row.get(5)?,
            branch: row.get(6)?,
            head: row.get(7)?,
            kind: row.get(8)?,
            title: row.get(9)?,
            body: row.get(10)?,
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Every entry of one part file.
pub fn read_part(path: &Path) -> Result<Vec<Entry>> {
    match open_to_read(path)? {
        Some(connection) => read_entries(&connection),
        None => Ok(Vec::new()),
    }
}

/// Every entry of one part file, with the machines a merged part names; others are its folder's.
pub fn read_part_with_machines(path: &Path) -> Result<PartContents> {
    match open_to_read(path)? {
        Some(connection) => Ok((read_entries(&connection)?, read_machines(&connection)?)),
        None => Ok((Vec::new(), Machines::new())),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use rusqlite::Connection;

    use crate::entry::Entry;
    use crate::store::part::{append, open_to_append, read_part};

    fn sample(id: &str) -> Entry {
        Entry {
            id: id.to_string(),
            created_at: "2026-12-19T10:00:00.000Z".into(),
            day: "2026-12-19".into(),
            agent: "claude".into(),
            model: None,
            session: "s1".into(),
            branch: Some("main".into()),
            head: None,
            kind: "fix".into(),
            title: "Title".into(),
            body: "Body".into(),
            topics: vec!["audio".into()],
            commits: vec!["a".repeat(40)],
        }
    }

    #[test]
    fn appended_entries_cannot_change_or_go() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("m").join("s1-0000abcd.db");
        let mut connection = open_to_append(&path).unwrap();
        append(&mut connection, &[sample(&"1".repeat(32))]).unwrap();
        for statement in [
            "UPDATE entries SET title = 'x'",
            "DELETE FROM entries",
            "UPDATE entry_topics SET topic = 'x'",
            "DELETE FROM entry_topics",
            "UPDATE entry_commits SET sha = 'x'",
            "DELETE FROM entry_commits",
            "INSERT OR REPLACE INTO entries SELECT id, created_at, day, agent, model, session, branch, head, kind, 'changed', body FROM entries",
            "REPLACE INTO entry_topics (rowid, entry_id, topic) SELECT rowid, entry_id, 'changed' FROM entry_topics",
            "REPLACE INTO entry_commits (rowid, entry_id, sha) SELECT rowid, entry_id, 'changed' FROM entry_commits",
        ] {
            let error = connection.execute(statement, []).unwrap_err().to_string();
            assert!(
                error.contains("journal is append-only"),
                "{statement}: {error}"
            );
        }
        assert_eq!(read_part(&path).unwrap(), vec![sample(&"1".repeat(32))]);
    }

    #[test]
    fn a_blank_file_reads_as_empty_and_a_foreign_version_is_refused() {
        let folder = tempfile::tempdir().unwrap();
        let blank = folder.path().join("blank.db");
        fs::write(&blank, b"").unwrap();
        assert!(read_part(&blank).unwrap().is_empty());
        let future = folder.path().join("future.db");
        let connection = Connection::open(&future).unwrap();
        connection
            .execute_batch("CREATE TABLE t (x); PRAGMA user_version = 9;")
            .unwrap();
        drop(connection);
        let error = read_part(&future).unwrap_err().to_string();
        assert!(error.contains("schema 9"), "{error}");
    }

    #[test]
    fn append_refuses_an_unknown_kind() {
        let folder = tempfile::tempdir().unwrap();
        let mut connection = open_to_append(&folder.path().join("s-00000000.db")).unwrap();
        let mut entry = sample(&"2".repeat(32));
        entry.kind = "chore".into();
        assert!(append(&mut connection, &[entry]).is_err());
    }
}
