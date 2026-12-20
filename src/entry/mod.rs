//! What an entry is: its fields, its kinds and the rules every entry meets (README.md, "Rules").

pub mod draft;
pub mod time;

use anyhow::{Result, bail};
use uuid::Uuid;

use crate::hex;

pub const KINDS: [&str; 9] = [
    "feature", "fix", "refactor", "decision", "issue", "review", "docs", "thought", "note",
];

/// An id is a UUID's 32 hex digits.
const ID_LENGTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: String,
    pub created_at: String,
    pub day: String,
    pub agent: String,
    pub model: Option<String>,
    pub session: String,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub topics: Vec<String>,
    pub commits: Vec<String>,
}

pub fn new_id() -> String {
    Uuid::new_v4().simple().to_string()
}

pub fn normalize_topic(topic: &str) -> String {
    topic
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

pub fn validate(entry: &Entry) -> Result<()> {
    if entry.id.len() != ID_LENGTH || !hex::is_hex(&entry.id) {
        bail!("entry id {:?} is not 32 hex digits", entry.id);
    }
    if !KINDS.contains(&entry.kind.as_str()) {
        bail!("kind `{}` is not one of: {}", entry.kind, KINDS.join(", "));
    }
    for (field, value) in [
        ("agent", &entry.agent),
        ("session", &entry.session),
        ("title", &entry.title),
        ("body", &entry.body),
    ] {
        if value.trim().is_empty() {
            bail!("entry {} has an empty {field}", entry.id);
        }
    }
    Ok(())
}
