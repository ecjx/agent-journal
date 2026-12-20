use std::ffi::OsString;
use std::io::{BufWriter, Write};
use std::path::PathBuf;

use anyhow::{Result, bail};
use chrono::Local;
use clap::Parser;

use crate::cache::{self, Indexed};
use crate::entry::time;
use crate::store;
use crate::tools::{render, repository_root};

/// How many matches an ambiguous id prefix lists.
const AMBIGUOUS_LIST: usize = 10;

/// Show the journal's entries of a day, a session or one entry.
#[derive(Parser)]
#[command(name = "read", version)]
struct Cli {
    /// The day, YYYY-MM-DD; today when left out
    day: Option<String>,
    /// One line an entry
    #[arg(long, conflicts_with = "dump")]
    titles: bool,
    /// Every entry of a session
    #[arg(long, conflicts_with_all = ["day", "id", "dump"])]
    session: Option<String>,
    /// The entry whose id starts with this
    #[arg(long, conflicts_with_all = ["day", "session", "dump"])]
    id: Option<String>,
    /// Every entry of one journal file, read without the repository (git's textconv)
    #[arg(long, conflicts_with_all = ["day", "session", "id"])]
    dump: Option<PathBuf>,
}

pub fn run(args: Vec<OsString>) -> Result<()> {
    let cli = Cli::parse_from(args);
    let stdout = std::io::stdout();
    let mut out = BufWriter::new(stdout.lock());
    if let Some(file) = &cli.dump {
        for entry in store::read_part(file)? {
            render::write_entry(&mut out, &entry, None)?;
        }
        out.flush()?;
        return Ok(());
    }
    let root = repository_root()?;
    if let Some(prefix) = &cli.id {
        let found = cache::with_cache(&root, |cache| {
            cache::by_id_prefix(&cache, prefix, AMBIGUOUS_LIST + 1)
        })?;
        match found.as_slice() {
            [] => bail!("no entry id starts with {prefix}"),
            [one] => write(&mut out, std::slice::from_ref(one), cli.titles)?,
            several => {
                let mut list = String::new();
                for indexed in several.iter().take(AMBIGUOUS_LIST) {
                    list.push_str(&format!(
                        "\n  {}  {}",
                        indexed.entry.id, indexed.entry.title
                    ));
                }
                bail!("{prefix} starts more than one entry id:{list}");
            }
        }
    } else if let Some(session) = &cli.session {
        let found = cache::with_cache(&root, |cache| cache::by_session(&cache, session))?;
        if found.is_empty() {
            writeln!(out, "no entries for session {session}")?;
        }
        write(&mut out, &found, cli.titles)?;
    } else {
        let day = match &cli.day {
            Some(day) => time::parse_day(day)?,
            None => Local::now().date_naive(),
        };
        let day = time::day(day);
        let found = cache::with_cache(&root, |cache| cache::by_day(&cache, &day))?;
        if found.is_empty() {
            writeln!(out, "no entries on {day}")?;
        } else if !cli.titles {
            writeln!(out, "# {day}\n")?;
        }
        write(&mut out, &found, cli.titles)?;
    }
    out.flush()?;
    Ok(())
}

fn write(out: &mut impl Write, found: &[Indexed], titles: bool) -> Result<()> {
    for indexed in found {
        if titles {
            render::write_title_line(out, &indexed.entry, Some(&indexed.machine))?;
        } else {
            render::write_entry(out, &indexed.entry, Some(&indexed.machine))?;
        }
    }
    Ok(())
}
