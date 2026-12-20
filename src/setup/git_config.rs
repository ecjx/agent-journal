//! What setup writes to git's config: this machine's name, and how git shows a part as text.

use std::path::Path;

use anyhow::{Context, Result};

use crate::machine;
use crate::repo::{git, paths};

const TEXTCONV_KEY: &str = "diff.agent-journal.textconv";

pub fn machine(root: &Path, requested: Option<&str>) -> Result<String> {
    if let Some(raw) = requested {
        let name =
            paths::slug(raw).with_context(|| format!("{raw:?} holds no letters or digits"))?;
        git::config_set(root, "--global", machine::KEY, &name)?;
        return Ok(format!("machine name: {name}"));
    }
    if let Some(name) = git::config_get(root, machine::KEY)? {
        return Ok(format!("machine name: {name} (kept)"));
    }
    let name = machine::host_name()
        .and_then(|host| paths::slug(&host))
        .context(
            "cannot make a machine name from the host name: run `journal setup --machine NAME`",
        )?;
    git::config_set(root, "--global", machine::KEY, &name)?;
    Ok(format!(
        "machine name: {name} (from the host name; change it with --machine)"
    ))
}

pub fn textconv(root: &Path) -> Result<String> {
    let reader = paths::tool_path(root, "read");
    // git runs textconv through sh on every OS, which reads forward slashes.
    let command = format!("\"{}\" --dump", reader.to_string_lossy().replace('\\', "/"));
    git::config_set(root, "--local", TEXTCONV_KEY, &command)?;
    Ok(format!(
        "git shows journal files as text: {TEXTCONV_KEY} = {command}"
    ))
}
