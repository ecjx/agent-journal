//! This machine's name: the folder its entries go to under `.journal/db/`, kept in git's global config.

use std::fs;
use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::repo::{git, paths};

pub const KEY: &str = "agent-journal.machine";

/// This machine's folder name under `.journal/db/`, from git config.
pub fn name(root: &Path) -> Result<String> {
    let Some(raw) = git::config_get(root, KEY)? else {
        bail!("this machine has no journal name yet: run `journal setup`");
    };
    paths::slug(&raw)
        .with_context(|| format!("git config {} = {raw:?} holds no letters or digits", KEY))
}

fn command_line(program: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(program).args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let text = text.trim();
    (output.status.success() && !text.is_empty()).then(|| text.to_string())
}

/// The host's own name: macOS's local host name, Windows's computer name, else `hostname`.
pub fn host_name() -> Option<String> {
    if cfg!(target_os = "macos")
        && let Some(name) = command_line("scutil", &["--get", "LocalHostName"])
    {
        return Some(name);
    }
    if let Ok(name) = std::env::var("COMPUTERNAME")
        && !name.trim().is_empty()
    {
        return Some(name);
    }
    if let Ok(name) = fs::read_to_string("/proc/sys/kernel/hostname")
        && !name.trim().is_empty()
    {
        return Some(name.trim().to_string());
    }
    command_line("hostname", &[])
}
