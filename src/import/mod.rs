//! Imports a Markdown journal of `YYYY/MM/DD.md` files, one entry per `## ` section (README.md, "Import").

mod markdown;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use chrono::{DateTime, Local, TimeZone};
use uuid::Uuid;

use crate::cache;
use crate::entry::{Entry, normalize_topic, time};
use crate::import::markdown::{Section, commit_tokens, day_files, sections};
use crate::repo::{git, paths};
use crate::store;

pub const IMPORT_SESSION: &str = "markdown-import";

const IMPORT_AGENT: &str = "markdown-import";

const IMPORT_KIND: &str = "note";

/// Seeds the ids of imported sections, so importing again finds the ones already in.
const ID_SEED: &str = "agent-journal:markdown-import:";

const MILLIS_PER_SECOND: i64 = 1000;

fn section_id(source: &str, index: usize) -> String {
    let seed = format!("{ID_SEED}{source}#{index}");
    Uuid::new_v5(&Uuid::NAMESPACE_URL, seed.as_bytes())
        .simple()
        .to_string()
}

fn local_midnight_millis(day: &str) -> Result<i64> {
    let date = time::parse_day(day)?;
    let midnight = date.and_hms_opt(0, 0, 0).context("midnight exists")?;
    let local = Local
        .from_local_datetime(&midnight)
        .earliest()
        .with_context(|| format!("{day} has no local midnight"))?;
    Ok(local.timestamp_millis())
}

pub fn run(root: &Path, dir: &Path) -> Result<()> {
    let dir = dir
        .canonicalize()
        .with_context(|| format!("cannot find {}", dir.display()))?;
    let real_root = root.canonicalize()?;
    let files = day_files(&dir)?;
    if files.is_empty() {
        bail!("{} holds no YYYY/MM/DD.md files", dir.display());
    }
    let mut found: Vec<(usize, usize, Section)> = Vec::new();
    let mut tokens: Vec<String> = Vec::new();
    let mut seen_tokens: HashSet<String> = HashSet::new();
    for (file_index, file) in files.iter().enumerate() {
        let text = fs::read_to_string(&file.path)
            .with_context(|| format!("cannot read {}", file.path.display()))?;
        for (index, section) in sections(&text).into_iter().enumerate() {
            if section.body.trim().is_empty() {
                bail!(
                    "{}:{} has a heading with no text under it",
                    file.path.display(),
                    section.line
                );
            }
            for token in commit_tokens(&section.body) {
                if seen_tokens.insert(token.clone()) {
                    tokens.push(token);
                }
            }
            found.push((file_index, index, section));
        }
    }
    let commits: HashMap<String, String> = tokens
        .iter()
        .cloned()
        .zip(git::resolve_commits(root, &tokens)?)
        .filter_map(|(token, sha)| sha.map(|sha| (token, sha)))
        .collect();
    // Blame gives each section the time its heading was committed; file order breaks ties.
    let blame: Vec<Option<Vec<i64>>> = files
        .iter()
        .map(|file| match file.path.strip_prefix(&real_root) {
            Ok(relative) => git::blame_times(root, &paths::repo_relative(Path::new(""), relative)),
            Err(_) => Ok(None),
        })
        .collect::<Result<_>>()?;
    let mut previous: HashMap<usize, i64> = HashMap::new();
    let mut entries = Vec::new();
    for (file_index, index, section) in found {
        let file = &files[file_index];
        let blamed = blame[file_index]
            .as_ref()
            .and_then(|times| times.get(section.line - 1))
            .copied()
            .filter(|seconds| *seconds > 0)
            .map(|seconds| seconds * MILLIS_PER_SECOND);
        let fallback =
            local_midnight_millis(&file.day)? + i64::try_from(index)? * MILLIS_PER_SECOND;
        let mut millis = blamed.unwrap_or(fallback);
        if let Some(last) = previous.get(&file_index)
            && millis <= *last
        {
            millis = last + 1;
        }
        previous.insert(file_index, millis);
        let created = DateTime::from_timestamp_millis(millis).context("time out of range")?;
        let mut entry_commits: Vec<String> = Vec::new();
        for token in commit_tokens(&section.body) {
            if let Some(sha) = commits.get(&token)
                && !entry_commits.contains(sha)
            {
                entry_commits.push(sha.clone());
            }
        }
        let topics: Vec<String> = section
            .title
            .split_once(" — ")
            .map(|(topic, _)| normalize_topic(topic))
            .filter(|topic| !topic.is_empty())
            .into_iter()
            .collect();
        let source = paths::repo_relative(&real_root, &file.path);
        let legacy_id = section_id(&file.relative, index);
        entries.push((
            legacy_id,
            Entry {
                id: section_id(&format!("path:{source}"), index),
                created_at: time::timestamp(created),
                day: file.day.clone(),
                agent: IMPORT_AGENT.to_string(),
                model: None,
                session: IMPORT_SESSION.to_string(),
                branch: None,
                head: None,
                kind: IMPORT_KIND.to_string(),
                title: section.title,
                body: section.body,
                topics,
                commits: entry_commits,
            },
            source,
        ));
    }
    let total = entries.len();
    let fresh = cache::with_cache(root, |cache| {
        if !cache.complete {
            bail!("cannot import with unreadable journal parts; no entries written");
        }
        let mut fresh = Vec::new();
        for (legacy_id, entry, source) in &entries {
            if let Some(old) = cache::by_id_prefix(&cache, &entry.id, 1)?.first() {
                if old.entry.title == entry.title && old.entry.body == entry.body {
                    continue;
                }
                // The id is the section's place, so different text there would be dropped.
                bail!(
                    "{source}: \"{}\" sits where \"{}\" was imported from; no entries written. \
                     Import a changed or rewritten journal from a folder with another name.",
                    entry.title,
                    old.entry.title
                );
            }
            // Old ids omitted the source directory. Only recognize matching content.
            if cache::by_id_prefix(&cache, legacy_id, 1)?
                .first()
                .is_some_and(|old| old.entry.title == entry.title && old.entry.body == entry.body)
            {
                continue;
            }
            fresh.push(entry.clone());
        }
        Ok(fresh)
    })?;
    if fresh.is_empty() {
        println!("nothing new: all {total} sections are already in the journal");
        return Ok(());
    }
    let part = store::append_import(root, IMPORT_SESSION, &fresh)?;
    println!(
        "imported {} of {total} sections from {} files into {}",
        fresh.len(),
        files.len(),
        paths::repo_relative(root, &part)
    );
    Ok(())
}
