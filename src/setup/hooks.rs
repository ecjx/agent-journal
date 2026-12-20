//! Agent hook configuration. Preserve unrelated hooks and settings on repeated setup.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

use crate::repo::git;

const CLAUDE_SETTINGS: &str = ".claude/settings.local.json";
const CODEX_SETTINGS: &str = ".codex/hooks.json";

const CLAUDE_COMMAND: &str = r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal" --model sonnet >/dev/null || { journal_status=$?; echo "Claude /journal failed (exit $journal_status)" >&2; exit "$journal_status"; }; fi"#;
const CODEX_COMMAND: &str = r#"root=$(git rev-parse --show-toplevel) || exit 1; case "$(uname -s)" in Darwin) os=macos;; *) os=linux;; esac; exec "$root/.journal/bin/$os/journal" codex-hook"#;
const CODEX_WINDOWS: &str = r#"& "$(git rev-parse --show-toplevel)/.journal/bin/windows/journal.exe" codex-hook; exit $LASTEXITCODE"#;

pub fn claude(root: &Path) -> Result<()> {
    let hook = json!({
        "type": "command",
        "command": CLAUDE_COMMAND,
        "timeout": 60
    });
    ignore_settings(root)?;
    install(root, CLAUDE_SETTINGS, &["SessionEnd"], &hook)
}

pub fn codex(root: &Path) -> Result<()> {
    let hook = json!({
        "type": "command",
        "command": CODEX_COMMAND,
        "commandWindows": CODEX_WINDOWS,
        "timeout": 3
    });
    install(root, CODEX_SETTINGS, &["SessionStart", "SessionEnd"], &hook)?;
    println!("Review and trust the journal hooks in Codex with /hooks.");
    Ok(())
}

fn install(root: &Path, file: &str, events: &[&str], hook: &Value) -> Result<()> {
    let path = root.join(file);
    let mut settings: Value = match fs::read(&path) {
        Ok(bytes) => {
            serde_json::from_slice(&bytes).with_context(|| format!("{file} is not JSON"))?
        }
        Err(error) if error.kind() == ErrorKind::NotFound => json!({}),
        Err(error) => return Err(error).with_context(|| format!("cannot read {file}")),
    };
    let object = settings
        .as_object_mut()
        .with_context(|| format!("{file} is not a JSON object"))?;
    let hooks = object.entry("hooks").or_insert_with(|| json!({}));
    let hooks = hooks
        .as_object_mut()
        .with_context(|| format!("hooks in {file} is not an object"))?;
    let mut changed = false;
    for event in events {
        let groups = hooks.entry(*event).or_insert_with(|| json!([]));
        let Some(groups) = groups.as_array_mut() else {
            bail!("hooks.{event} in {file} is not a list");
        };
        let existing = groups.iter_mut()
            .filter_map(|group| group.get_mut("hooks")?.as_array_mut())
            .flatten()
            .find(|item| {
                let command = item["command"].as_str().unwrap_or_default();
                item["command"] == hook["command"] || (file == CLAUDE_SETTINGS
                    && command.starts_with(r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal" --model sonnet >> "#)
                    && command.ends_with("2>&1; fi; exit 0"))
            });
        if let Some(existing) = existing {
            if existing["command"] == hook["command"] {
                continue;
            }
            *existing = hook.clone();
        } else {
            groups.push(json!({"hooks": [hook]}));
        }
        changed = true;
    }
    if changed {
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(
            &path,
            format!("{}\n", serde_json::to_string_pretty(&settings)?),
        )
        .with_context(|| format!("cannot write {file}"))?;
    }
    println!("{} hooks configured in {file}", events.join(", "));
    Ok(())
}

fn ignore_settings(root: &Path) -> Result<()> {
    if git::is_ignored(root, CLAUDE_SETTINGS)? {
        return Ok(());
    }
    let path = root.join(".gitignore");
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == ErrorKind::NotFound => Vec::new(),
        Err(error) => return Err(error).context("cannot read .gitignore"),
    };
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .context("cannot open .gitignore for append")?;
    if !bytes.is_empty() && !bytes.ends_with(b"\n") {
        writeln!(file)?;
    }
    writeln!(file, "{CLAUDE_SETTINGS}")?;
    println!("{CLAUDE_SETTINGS} added to .gitignore: it holds this machine's hook");
    Ok(())
}
