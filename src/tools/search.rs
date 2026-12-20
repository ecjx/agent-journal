use std::ffi::OsString;
use std::io::{BufWriter, Write};

use anyhow::Result;
use clap::Parser;

use crate::cache;
use crate::search::{self, Query};
use crate::tools::{render, repository_root};

/// Find journal entries by words, also inside longer words, topic or commit; a word found nowhere is widened to close words.
#[derive(Parser)]
#[command(name = "search", version)]
struct Cli {
    /// Words every entry must contain; 4 or more hex digits also match commit SHAs
    words: Vec<String>,
    /// Only entries with this topic, or one containing it or close to it
    #[arg(long)]
    topic: Option<String>,
    /// Only entries naming a commit, or written at one, whose SHA starts with this
    #[arg(long)]
    commit: Option<String>,
    /// How many entries to show
    #[arg(long, default_value_t = 20)]
    limit: usize,
    /// List the topics in use, most used first
    #[arg(long, conflicts_with_all = ["words", "topic", "commit"])]
    topics: bool,
}

pub fn run(args: Vec<OsString>) -> Result<()> {
    let cli = Cli::parse_from(args);
    let root = repository_root()?;
    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if cli.topics {
        for (topic, uses) in cache::with_cache(&root, |cache| cache::topic_counts(&cache))? {
            writeln!(out, "{uses:>5}  {topic}")?;
        }
        out.flush()?;
        return Ok(());
    }
    let query = Query {
        words: cli.words,
        topic: cli.topic,
        commit: cli.commit,
        limit: cli.limit,
    };
    let outcome = cache::with_cache(&root, |cache| search::run(&cache, &query))?;
    for widening in &outcome.widened {
        writeln!(out, "{} → {}", widening.word, widening.into.join(", "))?;
    }
    if let Some(topic) = &query.topic {
        if outcome.topics.is_empty() {
            writeln!(out, "no topic like {topic:?}: `search --topics` lists them")?;
        } else {
            writeln!(out, "topics: {}", outcome.topics.join(", "))?;
        }
    }
    if outcome.total == 0 {
        writeln!(out, "no entries match")?;
    } else if outcome.total > outcome.hits.len() {
        writeln!(
            out,
            "{} of {} entries (--limit shows more)",
            outcome.hits.len(),
            outcome.total
        )?;
    }
    for hit in &outcome.hits {
        render::write_title_line(&mut out, &hit.indexed.entry, Some(&hit.indexed.machine))?;
        writeln!(out, "    {}", hit.snippet)?;
    }
    out.flush()?;
    Ok(())
}
