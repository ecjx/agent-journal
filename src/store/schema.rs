//! A part's tables: its entries, with their topics and commits.

pub const SCHEMA_VERSION: i64 = 1;

pub const PAGE_SIZE: i64 = 512;

// Each table refuses UPDATE and DELETE, so no SQL client can rewrite what was written.
pub const SCHEMA: &str = "
CREATE TABLE entries (
    id TEXT PRIMARY KEY NOT NULL,
    created_at TEXT NOT NULL,
    day TEXT NOT NULL,
    agent TEXT NOT NULL,
    model TEXT,
    session TEXT NOT NULL,
    branch TEXT,
    head TEXT,
    kind TEXT NOT NULL,
    title TEXT NOT NULL,
    body TEXT NOT NULL
);
CREATE TABLE entry_topics (
    entry_id TEXT NOT NULL REFERENCES entries (id),
    topic TEXT NOT NULL,
    PRIMARY KEY (entry_id, topic)
);
CREATE TABLE entry_commits (
    entry_id TEXT NOT NULL REFERENCES entries (id),
    sha TEXT NOT NULL,
    PRIMARY KEY (entry_id, sha)
);
CREATE TRIGGER entries_no_update BEFORE UPDATE ON entries
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entries_no_delete BEFORE DELETE ON entries
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_topics_no_update BEFORE UPDATE ON entry_topics
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_topics_no_delete BEFORE DELETE ON entry_topics
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_commits_no_update BEFORE UPDATE ON entry_commits
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_commits_no_delete BEFORE DELETE ON entry_commits
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
";

// Only a merged part has this table: elsewhere an entry's machine is its part's folder.
pub const MACHINES_SCHEMA: &str = "
CREATE TABLE entry_machines (
    entry_id TEXT PRIMARY KEY NOT NULL REFERENCES entries (id),
    machine TEXT NOT NULL
);
CREATE TRIGGER entry_machines_no_update BEFORE UPDATE ON entry_machines
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_machines_no_delete BEFORE DELETE ON entry_machines
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER entry_machines_no_replace BEFORE INSERT ON entry_machines
WHEN EXISTS (SELECT 1 FROM entry_machines WHERE entry_id = new.entry_id OR rowid = new.rowid)
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
";

// REPLACE can delete a conflicting key or rowid without firing DELETE triggers.
pub const REPLACEMENT_GUARDS: &str = "
CREATE TRIGGER IF NOT EXISTS entries_no_replace BEFORE INSERT ON entries
WHEN EXISTS (SELECT 1 FROM entries WHERE id = new.id OR rowid = new.rowid)
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS entry_topics_no_replace BEFORE INSERT ON entry_topics
WHEN EXISTS (SELECT 1 FROM entry_topics WHERE (entry_id = new.entry_id AND topic = new.topic) OR rowid = new.rowid)
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
CREATE TRIGGER IF NOT EXISTS entry_commits_no_replace BEFORE INSERT ON entry_commits
WHEN EXISTS (SELECT 1 FROM entry_commits WHERE (entry_id = new.entry_id AND sha = new.sha) OR rowid = new.rowid)
BEGIN SELECT RAISE(ABORT, 'journal is append-only'); END;
";
