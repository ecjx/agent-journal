//! The local index over every part file in the working tree; derived, git-ignored, rebuilt at will.

mod lookup;
mod open;
mod query;
pub(crate) mod scan;
mod sync;

use rusqlite::Connection;

use crate::entry::Entry;

pub use lookup::{by_day, by_id_prefix, by_rowid, by_session, topic_counts};
pub use open::open;
pub(crate) use open::with_cache;
pub use query::{
    rank, rows_with_any_word, rows_with_sha, rows_with_topic, rows_with_word, topics,
    vocabulary_containing, vocabulary_near,
};

/// An entry with where it was found.
#[derive(Debug, Clone)]
pub struct Indexed {
    pub rowid: i64,
    pub machine: String,
    pub file: String,
    pub entry: Entry,
}

/// The open index; `open` hands it over level with the part files on disk.
pub struct Cache {
    connection: Connection,
    pub(crate) complete: bool,
}
