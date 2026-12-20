//! Machine-local configuration and opt-in agent integrations.

mod git_config;
mod hooks;

use std::fs;
use std::path::Path;

use anyhow::{Context, Result, bail};
use uuid::Uuid;

pub use git_config::{machine, textconv};

const SKILLS: [(&str, &str); 3] = [
    ("journal", include_str!("../../skills/journal/SKILL.md")),
    (
        "journal-read",
        include_str!("../../skills/journal-read/SKILL.md"),
    ),
    (
        "journal-search",
        include_str!("../../skills/journal-search/SKILL.md"),
    ),
];

fn skills(root: &Path, folder: &str) -> Result<()> {
    // Only the unedited Claude writer distributed before agent selection needs an upgrade.
    const LEGACY_WRITER: Uuid = uuid::uuid!("bc010740-100f-5da8-b3cd-95804b1e4d1d");
    for (name, content) in SKILLS {
        let directory = root.join(folder).join("skills").join(name);
        let path = directory.join("SKILL.md");
        if path.try_exists()? {
            let existing = fs::read_to_string(&path)
                .with_context(|| format!("cannot read {}", path.display()))?
                .replace("\r\n", "\n");
            if existing == content {
                continue;
            }
            if folder != ".claude"
                || name != "journal"
                || Uuid::new_v5(&Uuid::NAMESPACE_URL, existing.as_bytes()) != LEGACY_WRITER
            {
                bail!("preserving a different skill at {}", path.display());
            }
        }
        fs::create_dir_all(&directory)?;
        fs::write(&path, content).with_context(|| format!("cannot write {}", path.display()))?;
    }
    Ok(())
}

pub fn claude(root: &Path) -> Result<()> {
    skills(root, ".claude")?;
    hooks::claude(root)
}

pub fn codex(root: &Path) -> Result<()> {
    skills(root, ".agents")?;
    hooks::codex(root)
}

pub fn guidance() {
    println!(
        "\nFor the repository's AGENTS.md or CLAUDE.md:\n\n\
         ## Journal\n\n\
         - Record durable work with the journal skill or `.journal/bin/<os>/journal add` on stdin (`agent: codex`, `agent: agy`).\n\
         - Omit credentials, personal data and raw transcripts. Review entries before committing.\n\
         - Read with `.journal/bin/<os>/read [YYYY-MM-DD]` and `.journal/bin/<os>/search <words>`. \
         Use `macos`, `linux` or `windows` (`.exe`) for `<os>`."
    );
}
