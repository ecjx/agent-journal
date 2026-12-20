//! Markdown output shared by `read`, `search` and git's text conversion of parts.

use std::io::{self, Write};

use chrono::{DateTime, Local};

use crate::entry::Entry;
use crate::hex;

/// An entry's time on this machine's clock, `YYYY-MM-DD HH:MM`.
fn local_time(created_at: &str) -> String {
    DateTime::parse_from_rfc3339(created_at)
        .map(|time| {
            time.with_timezone(&Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|_| created_at.to_string())
}

fn metadata(entry: &Entry, machine: Option<&str>) -> String {
    let mut fields = vec![local_time(&entry.created_at)];
    if let Some(machine) = machine {
        fields.push(machine.to_string());
    }
    fields.push(match &entry.model {
        Some(model) => format!("{}/{model}", entry.agent),
        None => entry.agent.clone(),
    });
    fields.push(entry.kind.clone());
    match (&entry.branch, &entry.head) {
        (Some(branch), Some(head)) => fields.push(format!("{branch}@{}", hex::short(head))),
        (Some(branch), None) => fields.push(branch.clone()),
        (None, Some(head)) => fields.push(format!("@{}", hex::short(head))),
        (None, None) => {}
    }
    fields.push(hex::short(&entry.id).to_string());
    fields.join(" · ")
}

pub fn write_entry(out: &mut impl Write, entry: &Entry, machine: Option<&str>) -> io::Result<()> {
    writeln!(out, "## {}", entry.title)?;
    writeln!(out, "{}", metadata(entry, machine))?;
    let mut references = Vec::new();
    if !entry.topics.is_empty() {
        references.push(format!("topics: {}", entry.topics.join(", ")));
    }
    if !entry.commits.is_empty() {
        let commits: Vec<&str> = entry.commits.iter().map(|sha| hex::short(sha)).collect();
        references.push(format!("commits: {}", commits.join(", ")));
    }
    if !references.is_empty() {
        writeln!(out, "{}", references.join(" · "))?;
    }
    writeln!(out)?;
    writeln!(out, "{}", entry.body)?;
    writeln!(out)
}

pub fn write_title_line(
    out: &mut impl Write,
    entry: &Entry,
    machine: Option<&str>,
) -> io::Result<()> {
    writeln!(
        out,
        "{}  {}  {}  {}  {}",
        local_time(&entry.created_at),
        machine.unwrap_or("-"),
        entry.kind,
        hex::short(&entry.id),
        entry.title
    )
}
