//! Merges every part into one new part, then deletes the parts it holds (docs/how-it-works.md, "Merge").

use std::collections::HashMap;
use std::collections::hash_map::Entry as Slot;
use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};

use crate::cache::scan;
use crate::entry::Entry;
use crate::repo::paths;
use crate::store::{self, Machines};

pub fn run(root: &Path) -> Result<()> {
    let _lock = store::lock_for_merge(root)?;
    let mut sources: Vec<String> = Vec::new();
    for (folder, _) in scan::machine_folders(root)? {
        sources.extend(
            scan::scan_folder(root, &folder)?
                .into_iter()
                .map(|stamp| stamp.path),
        );
    }
    sources.sort();
    if sources.len() < 2 {
        println!(
            "nothing to merge: the journal has {} file(s)",
            sources.len()
        );
        return Ok(());
    }

    let db = paths::db_dir(root);
    let mut merged: HashMap<String, Entry> = HashMap::new();
    let mut machines = Machines::new();
    for source in &sources {
        let folder = source.split('/').next().unwrap_or_default();
        let (entries, named) = store::read_part_with_machines(&db.join(source))
            .with_context(|| format!("cannot read .journal/db/{source}; nothing merged"))?;
        for entry in entries {
            match merged.entry(entry.id.clone()) {
                // Branches that merged separately can hold copies of one entry.
                Slot::Occupied(slot) if *slot.get() == entry => {}
                Slot::Occupied(_) => bail!(
                    "entry {} in .journal/db/{source} differs from its copy in another file; nothing merged",
                    entry.id
                ),
                Slot::Vacant(slot) => {
                    let machine = named.get(&entry.id).map_or(folder, String::as_str);
                    machines.insert(entry.id.clone(), machine.to_string());
                    slot.insert(entry);
                }
            }
        }
    }
    let mut entries: Vec<Entry> = merged.into_values().collect();
    entries.sort_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)));

    let part = store::write_merged(root, &entries, &machines)?;
    let part = paths::repo_relative(root, &part);
    for source in &sources {
        fs::remove_file(db.join(source)).with_context(|| {
            format!(
                "every entry is in {part}, but .journal/db/{source} cannot be deleted; run `journal merge` again"
            )
        })?;
    }
    println!(
        "merged {} entries from {} files into {part} and deleted those files",
        entries.len(),
        sources.len()
    );
    Ok(())
}
