//! Writing entries: a draft given its id, time and place, appended to its session's part.

use std::path::{Path, PathBuf};

use anyhow::{Result, bail, ensure};
use chrono::Utc;
use uuid::Uuid;

use crate::entry::draft::Draft;
use crate::entry::{self, Entry, time};
use crate::machine;
use crate::repo::{git, paths};
use crate::store::lock::lock_for_append;
use crate::store::part::{
    Machines, append, append_merged, open_to_append, read_part_with_machines,
};
use crate::store::select::{new_merged_part, select_part};

/// An entry `add` wrote, and the part it went to.
pub struct Added {
    pub entry: Entry,
    pub part: PathBuf,
    /// The draft named no session, so `add` made one.
    pub new_session: bool,
}

/// Fills in a draft's id, time, branch, HEAD and full commit SHAs, and appends it.
pub fn add(root: &Path, draft: Draft) -> Result<Added> {
    let machine = machine::name(root)?;
    let resolved = git::resolve_commits(root, &draft.commits)?;
    let unknown: Vec<&str> = draft
        .commits
        .iter()
        .zip(&resolved)
        .filter(|(_, sha)| sha.is_none())
        .map(|(revision, _)| revision.as_str())
        .collect();
    if !unknown.is_empty() {
        bail!("git knows no commit {}", unknown.join(", "));
    }
    let mut commits: Vec<String> = Vec::new();
    for sha in resolved.into_iter().flatten() {
        if !commits.contains(&sha) {
            commits.push(sha);
        }
    }
    let head = git::head(root)?;
    let new_session = draft.session.is_none();
    let session = draft
        .session
        .unwrap_or_else(|| Uuid::new_v4().hyphenated().to_string());
    let now = Utc::now();
    let entry = Entry {
        id: entry::new_id(),
        created_at: time::timestamp(now),
        day: time::local_day(now),
        agent: draft.agent,
        model: draft.model,
        session,
        branch: git::branch(root)?,
        head,
        kind: draft.kind,
        title: draft.title,
        body: draft.body,
        topics: draft.topics,
        commits,
    };
    let part = append_to_session(
        root,
        &machine,
        &entry.session,
        entry.head.as_deref(),
        std::slice::from_ref(&entry),
    )?;
    Ok(Added {
        entry,
        part,
        new_session,
    })
}

pub(crate) fn append_import(root: &Path, session: &str, entries: &[Entry]) -> Result<PathBuf> {
    let machine = machine::name(root)?;
    let head = git::head(root)?;
    append_to_session(root, &machine, session, head.as_deref(), entries)
}

/// Appends entries to their session's open part, or to a new part when it has none.
fn append_to_session(
    root: &Path,
    machine: &str,
    session: &str,
    head: Option<&str>,
    entries: &[Entry],
) -> Result<PathBuf> {
    if entries.iter().any(|entry| entry.session != session) {
        bail!("cannot append another session's entries to this part");
    }
    let _lock = lock_for_append(root)?;
    let part = select_part(root, machine, session, head)?;
    refuse_ignored(root, &part)?;
    let mut connection = open_to_append(&part)?;
    append(&mut connection, entries)?;
    Ok(part)
}

fn refuse_ignored(root: &Path, part: &Path) -> Result<()> {
    let relative = paths::repo_relative(root, part);
    if git::is_ignored(root, &relative)? {
        bail!("git ignores {relative}; fix the ignore rules before writing a journal entry");
    }
    Ok(())
}

/// Writes entries, ordered by time then id, to a new merged part and reads them back.
pub(crate) fn write_merged(root: &Path, entries: &[Entry], machines: &Machines) -> Result<PathBuf> {
    let part = new_merged_part(root, &machine::name(root)?)?;
    refuse_ignored(root, &part)?;
    let mut connection = open_to_append(&part)?;
    append_merged(&mut connection, entries, machines)?;
    drop(connection);
    let (written, written_machines) = read_part_with_machines(&part)?;
    ensure!(
        written == entries && written_machines == *machines,
        "{} does not read back as written",
        part.display()
    );
    Ok(part)
}
