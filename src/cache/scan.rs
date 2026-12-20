//! What is on disk: the machine folders under `.journal/db/` and their part files, with sizes and modification times.

use std::fs::{self, Metadata};
use std::io::ErrorKind;
use std::path::Path;
use std::time::UNIX_EPOCH;

use anyhow::{Context, Result};

use crate::repo::paths;

/// A part file as found: its path under `.journal/db/`, its size and its modification time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stamp {
    pub path: String,
    pub size: i64,
    pub mtime: i64,
}

fn mtime_nanos(metadata: &Metadata) -> i64 {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |since| {
            i64::try_from(since.as_nanos()).unwrap_or(i64::MAX)
        })
}

/// The machine folders under `.journal/db/` with their modification times.
pub fn machine_folders(root: &Path) -> Result<Vec<(String, i64)>> {
    let db = paths::db_dir(root);
    let items = match fs::read_dir(&db) {
        Ok(items) => items,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error).with_context(|| format!("cannot list {}", db.display())),
    };
    let mut folders = Vec::new();
    for item in items {
        let item = item?;
        let metadata = item.metadata()?;
        if metadata.is_dir() {
            folders.push((
                item.file_name().to_string_lossy().into_owned(),
                mtime_nanos(&metadata),
            ));
        }
    }
    Ok(folders)
}

/// Every part file in one machine folder with its size and modification time.
pub fn scan_folder(root: &Path, machine: &str) -> Result<Vec<Stamp>> {
    let folder = paths::machine_dir(root, machine);
    let mut stamps = Vec::new();
    for item in
        fs::read_dir(&folder).with_context(|| format!("cannot list {}", folder.display()))?
    {
        let item = item?;
        let name = item.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".db") {
            continue;
        }
        let metadata = item.metadata()?;
        if metadata.is_file() {
            stamps.push(Stamp {
                path: format!("{machine}/{name}"),
                size: i64::try_from(metadata.len()).unwrap_or(i64::MAX),
                mtime: mtime_nanos(&metadata),
            });
        }
    }
    Ok(stamps)
}
