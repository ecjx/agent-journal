//! The part rule: a session appends to a part of its own only while no commit holds that part (README.md, "Rules").

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::entry;
use crate::hex;
use crate::repo::{git, paths};
use crate::store::part;

/// The hex digits after a session's name that tell its parts apart.
const SUFFIX_LENGTH: usize = 8;

const MERGED_PREFIX: &str = "merged-";

fn is_part_of(name: &str, prefix: &str) -> bool {
    name.strip_prefix(prefix)
        .and_then(|rest| rest.strip_suffix(".db"))
        .is_some_and(|suffix| suffix.len() == SUFFIX_LENGTH && hex::is_hex(suffix))
}

fn matching_parts(folder: &Path, prefix: &str) -> Result<Vec<String>> {
    let mut parts: Vec<String> = Vec::new();
    if folder.try_exists()? {
        for item in
            fs::read_dir(folder).with_context(|| format!("cannot list {}", folder.display()))?
        {
            let item = item?;
            let name = item.file_name().to_string_lossy().into_owned();
            if is_part_of(&name, prefix) && item.file_type()?.is_file() {
                parts.push(name);
            }
        }
    }
    parts.sort();
    Ok(parts)
}

// A session-end hook has only a few seconds, even with a cold index.
pub(crate) fn session_recorded(
    root: &Path,
    machine: &str,
    session: &str,
    agent: &str,
) -> Result<bool> {
    let folder = paths::machine_dir(root, machine);
    let prefix = format!("{}-", paths::file_safe(session));
    let mut parts = matching_parts(&folder, &prefix)?;
    parts.extend(matching_parts(&folder, MERGED_PREFIX)?);
    for name in parts {
        if part::has_entry(&folder.join(name), session, agent)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The part a session writes to: one of its own absent from HEAD and the index, else a new one.
///
/// A committed part never changes, so no two branches hold different files under one path.
pub fn select_part(
    root: &Path,
    machine: &str,
    session: &str,
    head: Option<&str>,
) -> Result<PathBuf> {
    let folder = paths::machine_dir(root, machine);
    let prefix = format!("{}-", paths::file_safe(session));
    let parts = matching_parts(&folder, &prefix)?;
    if !parts.is_empty() {
        let tracked = git::tracked_names(root, head, &paths::repo_relative(root, &folder))?;
        for name in parts {
            let path = folder.join(&name);
            if !tracked.contains(&name) && part::belongs_to(&path, session)? {
                return Ok(path);
            }
        }
    }
    unused_part(&folder, &prefix)
}

/// The path for a new merged part in this machine's folder.
pub fn new_merged_part(root: &Path, machine: &str) -> Result<PathBuf> {
    unused_part(&paths::machine_dir(root, machine), MERGED_PREFIX)
}

fn unused_part(folder: &Path, prefix: &str) -> Result<PathBuf> {
    loop {
        let suffix = &entry::new_id()[..SUFFIX_LENGTH];
        let candidate = folder.join(format!("{prefix}{suffix}.db"));
        if !candidate.try_exists()? {
            return Ok(candidate);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::store::select::is_part_of;

    #[test]
    fn parts_are_named_for_their_session() {
        assert!(is_part_of("s1-0a1b2c3d.db", "s1-"));
        assert!(!is_part_of("s1-0a1b2c3d-0a1b2c3d.db", "s1-"));
        assert!(!is_part_of("s10-0a1b2c3d.db", "s1-"));
    }
}
