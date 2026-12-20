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

/// Text ids of the skills earlier versions installed: setup replaces only these unedited texts.
const EARLIER_SKILLS: [Uuid; 4] = [
    uuid::uuid!("bc010740-100f-5da8-b3cd-95804b1e4d1d"), // the Claude writer before agent selection
    uuid::uuid!("c2d97d72-c828-5b2a-87b3-4e79aef4f69d"), // journal, 2736f01
    uuid::uuid!("4979e9a9-97f2-5990-b5ab-4e57042e620c"), // journal-search, 2736f01
    uuid::uuid!("edaedebf-051f-5266-a0c4-25a3afaeee1e"), // journal, 67aae1c
];

fn text_id(text: &str) -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, text.as_bytes())
}

fn skills(root: &Path, folder: &str) -> Result<()> {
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
            if !EARLIER_SKILLS.contains(&text_id(&existing)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skill_text_is_pinned_so_its_deployed_copies_can_upgrade() {
        let pinned = [
            uuid::uuid!("56abce71-77d7-508c-8386-3a80a3c20205"),
            uuid::uuid!("6a61de49-f1d8-53a1-a3e7-f1c4199c1c63"),
            uuid::uuid!("e28d7457-d368-5fc7-bbea-662c16038a63"),
        ];
        assert_eq!(
            SKILLS.map(|(_, text)| text_id(text)),
            pinned,
            "a skill changed: add the id pinned here to EARLIER_SKILLS, then pin the new one"
        );
    }
}
