use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use serde_json::{Value, json};

use crate::entry::draft;
use crate::hex;
use crate::repo::paths;
use crate::tools::repository_root;
use crate::{import, machine, merge, setup, store};

/// Write to the repository's append-only journal; the only tool that writes to it.
#[derive(Parser)]
#[command(name = "journal", version)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Append an entry from stdin: `key: value` headers, a blank line, then the Markdown body.
    ///
    /// Headers: agent, kind, title (required); model, session; topic and commit (repeatable).
    Add,
    /// Import a Markdown journal of YYYY/MM/DD.md files; each `## ` section becomes an entry.
    ImportMarkdown { dir: PathBuf },
    /// Merge every journal file, from all machines, into one new file and delete the merged files.
    Merge,
    /// Configure the machine and git textconv, optionally install agent hooks and skills.
    Setup {
        #[arg(long, conflicts_with = "no_machine")]
        machine: Option<String>,
        /// Leave the machine name unchanged.
        #[arg(long)]
        no_machine: bool,
        /// Leave git's textconv unchanged.
        #[arg(long)]
        no_git: bool,
        /// Give Claude Code journaling instructions at startup and verify at session end.
        #[arg(long)]
        claude: bool,
        /// Give Codex journaling instructions at startup and verify at session end.
        #[arg(long)]
        codex: bool,
    },
    #[command(hide = true)]
    ClaudeHook,
    #[command(hide = true)]
    CodexHook,
}

/// What a session hook says for one agent.
struct HookAgent {
    name: &'static str,
    label: &'static str,
    skill: &'static str,
}

const CLAUDE: HookAgent = HookAgent {
    name: "claude",
    label: "Claude Code",
    skill: "/journal",
};
const CODEX: HookAgent = HookAgent {
    name: "codex",
    label: "Codex",
    skill: "$journal",
};

pub fn run(args: Vec<OsString>) -> Result<()> {
    let cli = Cli::parse_from(args);
    let root = repository_root()?;
    match cli.command {
        Command::Add => add(&root),
        Command::ImportMarkdown { dir } => import::run(&root, &dir),
        Command::Merge => merge::run(&root),
        Command::Setup {
            machine,
            no_machine,
            no_git,
            claude,
            codex,
        } => {
            if !no_machine {
                println!("{}", setup::machine(&root, machine.as_deref())?);
            }
            if !no_git {
                println!("{}", setup::textconv(&root)?);
            }
            if claude {
                setup::claude(&root)?;
            }
            if codex {
                setup::codex(&root)?;
            }
            setup::guidance();
            Ok(())
        }
        Command::ClaudeHook => session_hook(&root, &CLAUDE),
        Command::CodexHook => session_hook(&root, &CODEX),
    }
}

fn session_hook(root: &Path, agent: &HookAgent) -> Result<()> {
    let label = agent.label;
    let event: Value = serde_json::from_reader(std::io::stdin().lock())
        .with_context(|| format!("invalid {label} hook JSON"))?;
    let session = event["session_id"]
        .as_str()
        .filter(|id| !id.is_empty() && paths::file_safe(id) == *id)
        .with_context(|| format!("invalid {label} session_id"))?;
    match event["hook_event_name"].as_str() {
        Some("SessionStart") => {
            let context = format!(
                "Before finishing work worth recording, use the {} skill with `agent: {}` and `session: {session}`. Check existing entries first. Skip questions-only work. Never record secrets, personal data or raw transcripts.",
                agent.skill, agent.name
            );
            println!(
                "{}",
                json!({"hookSpecificOutput": {
                    "hookEventName": "SessionStart", "additionalContext": context
                }})
            );
        }
        Some("SessionEnd") => {
            let machine = machine::name(root)?;
            // Exit 0: Claude Code reports any other code as a failed hook, and a questions-only session is no failure.
            if !store::session_recorded(root, &machine, session, agent.name)? {
                eprintln!(
                    "no journal entry for this {label} session on this machine; expected for questions-only sessions"
                );
            }
        }
        _ => bail!("unsupported {label} hook_event_name"),
    }
    Ok(())
}

fn add(root: &Path) -> Result<()> {
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .context("the entry on stdin is not UTF-8 text")?;
    let added = store::add(root, draft::parse(&text)?)?;
    println!(
        "added {} to {}",
        hex::short(&added.entry.id),
        paths::repo_relative(root, &added.part)
    );
    if added.new_session {
        let session = &added.entry.session;
        println!("session {session} (pass `session: {session}` to add to it)");
    }
    Ok(())
}
