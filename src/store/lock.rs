//! The lock that keeps writers away while a merge deletes the parts they could be writing to.

use std::fs::{self, File};
use std::path::Path;

use anyhow::{Context, Result};

use crate::repo::paths;

fn open(root: &Path) -> Result<File> {
    let path = paths::lock_file(root);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)
            .with_context(|| format!("cannot create {}", folder.display()))?;
    }
    File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .with_context(|| format!("cannot open {}", path.display()))
}

/// Held by a writer while it picks a part and appends to it; writers do not block each other.
pub(super) fn lock_for_append(root: &Path) -> Result<File> {
    let file = open(root)?;
    file.lock_shared().context("cannot lock the journal")?;
    Ok(file)
}

/// Held by a merge from its first read to its last delete.
pub(crate) fn lock_for_merge(root: &Path) -> Result<File> {
    let file = open(root)?;
    file.lock().context("cannot lock the journal")?;
    Ok(file)
}
