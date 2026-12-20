//! SQLite plumbing the store and the cache share: opening, waiting out locks, creating a schema once.

use std::fs;
use std::path::Path;
use std::time::Duration;

use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

const BUSY_TIMEOUT: Duration = Duration::from_secs(30);

pub fn open(path: &Path, flags: OpenFlags) -> Result<Connection> {
    let connection = Connection::open_with_flags(path, flags)
        .with_context(|| format!("cannot open {}", path.display()))?;
    connection.busy_timeout(BUSY_TIMEOUT)?;
    Ok(connection)
}

/// Opens a database to write, creating it and its folder when they are missing.
pub fn open_to_write(path: &Path) -> Result<Connection> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    open(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_CREATE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
}

pub fn version(connection: &Connection) -> Result<i64> {
    Ok(connection.pragma_query_value(None, "user_version", |row| row.get(0))?)
}

pub fn create_schema(connection: &mut Connection, schema: &str, schema_version: i64) -> Result<()> {
    let transaction = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
    // Another writer may have created the schema while this one waited for the lock.
    if version(&transaction)? == 0 {
        transaction.execute_batch(schema)?;
        transaction.pragma_update(None, "user_version", schema_version)?;
    }
    transaction.commit()?;
    Ok(())
}
