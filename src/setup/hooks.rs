//! Agent hook configuration. Preserve unrelated hooks and settings on repeated setup.

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};

const CLAUDE_SETTINGS: &str = ".claude/settings.json";
const CLAUDE_LOCAL_SETTINGS: &str = ".claude/settings.local.json";
const CODEX_SETTINGS: &str = ".codex/hooks.json";

// Claude Code has no Windows command: it runs hooks in sh, and in Git Bash on Windows.
const CLAUDE_COMMAND: &str = r#"root=$(git rev-parse --show-toplevel) || exit 1; case "$(uname -s)" in Darwin) tool=macos/journal;; MINGW*|MSYS*|CYGWIN*) tool=windows/journal.exe;; *) tool=linux/journal;; esac; exec "$root/.journal/bin/$tool" claude-hook"#;
// Earlier releases ran a second Claude at session end; setup removes that hook.
const EARLIER_CLAUDE_HOOK: &str =
    r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal""#;
const CODEX_COMMAND: &str = r#"root=$(git rev-parse --show-toplevel) || exit 1; case "$(uname -s)" in Darwin) os=macos;; *) os=linux;; esac; exec "$root/.journal/bin/$os/journal" codex-hook"#;
const CODEX_WINDOWS: &str = r#"& "$(git rev-parse --show-toplevel)/.journal/bin/windows/journal.exe" codex-hook; exit $LASTEXITCODE"#;

pub fn claude(root: &Path) -> Result<()> {
    let hook = json!({
        "type": "command",
        "command": CLAUDE_COMMAND,
        "timeout": 3
    });
    install(
        root,
        CLAUDE_SETTINGS,
        &["SessionStart", "SessionEnd"],
        &hook,
    )?;
    remove_earlier_claude_hook(root)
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
    let mut settings = read_settings(root, file)?.unwrap_or_else(|| json!({}));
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
        let present = groups
            .iter()
            .filter_map(|group| group.get("hooks")?.as_array())
            .flatten()
            .any(|item| item["command"] == hook["command"]);
        if !present {
            groups.push(json!({"hooks": [hook]}));
            changed = true;
        }
    }
    if changed {
        write_settings(root, file, &settings)?;
    }
    println!("{} hooks configured in {file}", events.join(", "));
    Ok(())
}

fn remove_earlier_claude_hook(root: &Path) -> Result<()> {
    let file = CLAUDE_LOCAL_SETTINGS;
    let Some(mut settings) = read_settings(root, file)? else {
        return Ok(());
    };
    let Some(hooks) = settings.get_mut("hooks").and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let Some(groups) = hooks.get_mut("SessionEnd").and_then(Value::as_array_mut) else {
        return Ok(());
    };
    let mut removed = false;
    for group in groups.iter_mut() {
        if let Some(items) = group.get_mut("hooks").and_then(Value::as_array_mut) {
            let count = items.len();
            items.retain(|item| {
                !item["command"]
                    .as_str()
                    .is_some_and(|command| command.starts_with(EARLIER_CLAUDE_HOOK))
            });
            removed |= items.len() != count;
        }
    }
    if !removed {
        return Ok(());
    }
    groups.retain(|group| {
        group["hooks"]
            .as_array()
            .is_none_or(|items| !items.is_empty())
    });
    if groups.is_empty() {
        hooks.shift_remove("SessionEnd");
    }
    if hooks.is_empty()
        && let Some(object) = settings.as_object_mut()
    {
        object.shift_remove("hooks");
    }
    write_settings(root, file, &settings)?;
    println!("the earlier `claude -p \"/journal\"` end hook removed from {file}");
    Ok(())
}

/// The file's JSON, or `None` when there is no file.
fn read_settings(root: &Path, file: &str) -> Result<Option<Value>> {
    match fs::read(root.join(file)) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .with_context(|| format!("{file} is not JSON")),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error).with_context(|| format!("cannot read {file}")),
    }
}

fn write_settings(root: &Path, file: &str, settings: &Value) -> Result<()> {
    let path = root.join(file);
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::write(
        &path,
        format!("{}\n", serde_json::to_string_pretty(settings)?),
    )
    .with_context(|| format!("cannot write {file}"))
}
