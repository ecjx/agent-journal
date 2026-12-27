mod common;

use std::fs;
use std::time::Duration;

use common::{MACHINE, Scratch};
use serde_json::json;

#[test]
fn entries_round_trip_through_add_read_and_search() {
    let scratch = Scratch::new();
    let sha = scratch.git(&["rev-parse", "HEAD"]).trim().to_string();
    let entry = format!(
        "agent: claude\nmodel: claude-opus-5-5\nsession: s1\nkind: fix\ntitle: Payments — webhook retries\ntopic: Payment Webhooks\ncommit: {}\n\nThe webhook retried too often.\n",
        &sha[..8]
    );
    scratch.ok("journal", &["add"], &entry);
    scratch.add(
        "s1",
        "Docs — 数据库 title",
        "The title reads 数据库 in Chinese.",
    );

    let titles = scratch.ok("read", &["--titles"], "");
    assert!(titles.contains("Payments — webhook retries"), "{titles}");
    assert!(titles.contains("Docs — 数据库 title"), "{titles}");
    let full = scratch.ok("read", &[], "");
    assert!(
        full.contains("claude/claude-opus-5-5 · fix · main@"),
        "{full}"
    );
    assert!(
        full.contains(&format!(
            "topics: payment webhooks · commits: {}",
            &sha[..8]
        )),
        "{full}"
    );

    let typo = scratch.ok("search", &["webhok"], "");
    assert!(typo.starts_with("webhok → webhook"), "{typo}");
    assert!(typo.contains("Payments — webhook retries"), "{typo}");
    let short_chinese = scratch.ok("search", &["数据"], "");
    assert!(
        short_chinese.contains("Docs — 数据库 title"),
        "{short_chinese}"
    );
    assert!(
        !short_chinese.contains("webhook retries"),
        "{short_chinese}"
    );
    let inner_chinese = scratch.ok("search", &["据库"], "");
    assert!(
        inner_chinese.contains("Docs — 数据库 title"),
        "{inner_chinese}"
    );
    let prefix = scratch.ok("search", &["webh"], "");
    assert!(prefix.contains("Payments — webhook retries"), "{prefix}");
    assert!(!prefix.contains('→'), "{prefix}");
    let inside = scratch.ok("search", &["hook"], "");
    assert!(inside.contains("Payments — webhook retries"), "{inside}");
    assert!(!inside.contains('→'), "{inside}");
    let by_commit = scratch.ok("search", &[&sha[..6]], "");
    let first_hit = by_commit.lines().next().unwrap();
    assert!(
        first_hit.contains("Payments — webhook retries"),
        "{by_commit}"
    );
    let by_topic = scratch.ok("search", &["--topic", "payment webhoks"], "");
    assert!(
        by_topic.starts_with("topics: payment webhooks"),
        "{by_topic}"
    );
    let topics = scratch.ok("search", &["--topics"], "");
    assert_eq!(topics.trim(), "1  payment webhooks");
    assert_eq!(
        scratch.ok("search", &["nothing-like-this"], "").trim(),
        "no entries match"
    );
}

#[test]
fn add_refuses_bad_entries_and_writes_nothing() {
    let scratch = Scratch::new();
    let unknown = scratch.fails(
        "journal",
        &["add"],
        "agent: a\nkind: fix\ntitle: t\ncommit: 0123456789abcdef\n\nbody\n",
    );
    assert!(
        unknown.contains("git knows no commit 0123456789abcdef"),
        "{unknown}"
    );
    let untitled = scratch.fails("journal", &["add"], "agent: a\nkind: fix\n\nbody\n");
    assert!(untitled.contains("missing header `title:`"), "{untitled}");
    assert!(scratch.parts().is_empty());
}

#[test]
fn add_needs_a_machine_name() {
    let scratch = Scratch::new();
    scratch.git(&["config", "--unset", "agent-journal.machine"]);
    let error = scratch.fails(
        "journal",
        &["add"],
        "agent: a\nkind: fix\ntitle: t\n\nbody\n",
    );
    assert!(error.contains("run `journal setup`"), "{error}");
}

#[test]
fn a_session_writes_one_part_until_that_part_is_committed() {
    let scratch = Scratch::new();
    let first = scratch.add("s1", "One", "first");
    assert_eq!(scratch.add("s1", "Two", "second"), first);
    assert_eq!(scratch.parts().len(), 1);
    scratch.commit_all("Journal");
    let committed = fs::read(scratch.repo.join(&first)).unwrap();

    let next = scratch.add("s1", "Three", "third");
    assert_ne!(next, first);
    assert_eq!(fs::read(scratch.repo.join(&first)).unwrap(), committed);
    assert_eq!(
        scratch
            .ok("read", &["--session", "s1", "--titles"], "")
            .lines()
            .count(),
        3
    );
}

#[test]
fn a_session_across_a_branch_switch_merges_without_conflict() {
    let scratch = Scratch::new();
    scratch.git(&["checkout", "-q", "-b", "x"]);
    scratch.add("s1", "On x", "written on x");
    scratch.commit_all("Journal on x");
    scratch.git(&["checkout", "-q", "main"]);
    scratch.git(&["checkout", "-q", "-b", "y"]);
    scratch.add("s1", "On y", "written on y");
    scratch.commit_all("Journal on y");

    scratch.git(&["merge", "-q", "--no-edit", "x"]);
    assert_eq!(scratch.parts().len(), 2);
    let titles = scratch.ok("read", &["--session", "s1", "--titles"], "");
    assert!(
        titles.contains("On x") && titles.contains("On y"),
        "{titles}"
    );
}

#[test]
fn a_stacked_branch_merges_after_its_base_is_squash_merged() {
    let scratch = Scratch::new();
    scratch.git(&["checkout", "-q", "-b", "base"]);
    scratch.add("s1", "Base work", "on the base branch");
    scratch.commit_all("Journal on base");
    scratch.git(&["checkout", "-q", "-b", "stacked"]);
    scratch.add("s1", "Stacked work", "on the stacked branch");
    scratch.commit_all("Journal on stacked");

    scratch.git(&["checkout", "-q", "main"]);
    scratch.git(&["merge", "-q", "--squash", "base"]);
    scratch.git(&["commit", "-q", "-m", "Squash base"]);
    scratch.git(&["merge", "-q", "--no-edit", "stacked"]);
    assert_eq!(scratch.ok("read", &["--titles"], "").lines().count(), 2);
}

#[test]
fn the_cache_follows_parts_that_come_and_go_and_rebuilds_when_stale() {
    let scratch = Scratch::new();
    let part = scratch.add("s1", "Gone soon", "a vanishing entry");
    assert!(
        scratch
            .ok("search", &["vanishing"], "")
            .contains("Gone soon")
    );
    fs::remove_file(scratch.repo.join(&part)).unwrap();
    assert_eq!(
        scratch.ok("search", &["vanishing"], "").trim(),
        "no entries match"
    );

    scratch.add("s2", "Kept", "a lasting entry");
    let cache = scratch.repo.join(".journal/cache/index.db");
    let connection = rusqlite::Connection::open(&cache).unwrap();
    connection.pragma_update(None, "user_version", 99).unwrap();
    drop(connection);
    assert!(scratch.ok("search", &["lasting"], "").contains("Kept"));
}

#[test]
fn a_part_that_cannot_be_read_is_tried_again_on_every_run() {
    /// Longer than the cache's settle window (`SETTLE`, src/cache/sync.rs), so the folder counts as seen.
    const PAST_SETTLE: Duration = Duration::from_millis(2_500);
    let scratch = Scratch::new();
    let folder = scratch.repo.join(".journal/db/other");
    fs::create_dir_all(&folder).unwrap();
    let connection = rusqlite::Connection::open(folder.join("s9-0000abcd.db")).unwrap();
    connection
        .execute_batch("CREATE TABLE t (x); PRAGMA user_version = 9;")
        .unwrap();
    drop(connection);
    std::thread::sleep(PAST_SETTLE);
    for run in 1..=2 {
        let output = scratch.run("read", &["--titles"], "");
        let warnings = String::from_utf8(output.stderr).unwrap();
        assert!(output.status.success(), "run {run}: {warnings}");
        assert!(
            warnings.contains("skipping .journal/db/other/s9-0000abcd.db"),
            "run {run}: {warnings}"
        );
    }
}

#[test]
fn read_finds_an_entry_by_id_prefix_and_lists_ambiguous_ones() {
    let scratch = Scratch::new();
    for index in 0..17 {
        scratch.add("s1", &format!("Entry {index}"), "body");
    }
    // Seventeen ids over sixteen hex digits: some first digit is shared.
    let ids: Vec<String> = scratch
        .ok("read", &["--titles"], "")
        .lines()
        .map(|line| line.split("  ").nth(3).unwrap().to_string())
        .collect();
    let shared = (0..ids.len())
        .find_map(|i| {
            ids[i + 1..]
                .iter()
                .find(|other| other[..1] == ids[i][..1])
                .map(|_| &ids[i][..1])
        })
        .unwrap();
    let ambiguous = scratch.fails("read", &["--id", shared], "");
    assert!(
        ambiguous.contains("starts more than one entry id"),
        "{ambiguous}"
    );
    let one = scratch.ok("read", &["--id", &ids[5]], "");
    assert!(one.starts_with("## Entry 5\n"), "{one}");
    assert!(
        scratch
            .fails("read", &["--id", "zz"], "")
            .contains("hex digits")
    );
}

#[test]
fn dump_reads_a_part_from_outside_any_repository() {
    let scratch = Scratch::new();
    let part = scratch
        .repo
        .join(scratch.add("s1", "Dumped", "text of the dump"));
    let outside = tempfile::tempdir().unwrap();
    let output = std::process::Command::new(common::tool_file(&scratch.bin, "read"))
        .args(["--dump", part.to_str().unwrap()])
        .current_dir(outside.path())
        .output()
        .unwrap();
    assert!(output.status.success());
    let text = String::from_utf8(output.stdout).unwrap();
    assert!(
        text.starts_with("## Dumped\n") && text.contains("text of the dump"),
        "{text}"
    );
}

#[test]
fn import_turns_sections_into_entries_once() {
    let scratch = Scratch::new();
    let sha = scratch.git(&["rev-parse", "HEAD"]).trim().to_string();
    scratch.commit_file(
        "docs/journal/2026/12/18.md",
        &format!(
            "# 2026-12-18\n\n## Payment webhooks — retries\n\nLimits after `{}`.\n\n```\n## not a heading\n```\n\n---\n\n## Menus\n\nTitle text.\n",
            &sha[..8]
        ),
        "Day 18",
    );
    scratch.commit_file(
        "docs/journal/2026/12/19.md",
        "# 2026-12-19\n\n## Late — one\n\nMore.\n",
        "Day 19",
    );
    scratch.commit_file("docs/journal/2026/12/glossary.md", "| Day |\n", "Glossary");

    let first = scratch.ok("journal", &["import-markdown", "docs/journal"], "");
    assert!(
        first.starts_with("imported 3 of 3 sections from 2 files"),
        "{first}"
    );
    let again = scratch.ok("journal", &["import-markdown", "docs/journal"], "");
    assert!(again.starts_with("nothing new"), "{again}");

    let day = scratch.ok("read", &["2026-12-18"], "");
    assert!(day.contains("## Payment webhooks — retries\n"), "{day}");
    assert!(
        day.contains(&format!(
            "topics: payment webhooks · commits: {}",
            &sha[..8]
        )),
        "{day}"
    );
    assert!(day.contains("## not a heading"), "{day}");
    assert!(day.contains("markdown-import · note"), "{day}");
    assert_eq!(
        scratch
            .ok("read", &["2026-12-19", "--titles"], "")
            .lines()
            .count(),
        1
    );
}

#[test]
fn import_refuses_a_section_that_changed_where_one_was_imported() {
    let scratch = Scratch::new();
    scratch.commit_file(
        "docs/journal/2026/12/19.md",
        "# 2026-12-19\n\n## First — one\n\nbody one\n",
        "Day 19",
    );
    scratch.ok("journal", &["import-markdown", "docs/journal"], "");
    scratch.commit_file(
        "docs/journal/2026/12/19.md",
        "# 2026-12-19\n\n## Late — three\n\nbody three\n",
        "Day 19 written again",
    );

    let refused = scratch.fails("journal", &["import-markdown", "docs/journal"], "");
    assert!(
        refused.contains("docs/journal/2026/12/19.md") && refused.contains("Late — three"),
        "{refused}"
    );
    let titles = scratch.ok("read", &["2026-12-19", "--titles"], "");
    assert!(
        titles.contains("First — one") && !titles.contains("Late — three"),
        "{titles}"
    );
}

#[test]
fn setup_wires_the_machine_the_textconv_and_each_hook_once() {
    let scratch = Scratch::new();
    scratch.git(&["config", "--unset", "agent-journal.machine"]);
    let printed = scratch.ok(
        "journal",
        &["setup", "--claude", "--machine", "Test Box"],
        "",
    );
    assert!(printed.contains("machine name: test-box"), "{printed}");
    assert_eq!(
        scratch
            .git(&["config", "--global", "agent-journal.machine"])
            .trim(),
        "test-box"
    );
    scratch.ok("journal", &["setup", "--claude"], "");
    let settings = fs::read_to_string(scratch.repo.join(".claude/settings.json")).unwrap();
    assert_eq!(settings.matches("claude-hook").count(), 2, "{settings}");
    for untouched in [".claude/settings.local.json", ".gitignore"] {
        assert!(!scratch.repo.join(untouched).exists(), "{untouched}");
    }

    // As a deployment leaves it: the tools under .journal/bin/<os>/ and the attributes.
    common::install_tools(
        &scratch
            .repo
            .join(".journal/bin")
            .join(agent_journal::repo::paths::OS_FOLDER),
    );
    fs::write(
        scratch.repo.join(".gitattributes"),
        ".journal/db/**/*.db -text -merge diff=agent-journal\n",
    )
    .unwrap();
    scratch.add("s1", "Seen through textconv", "git shows this as text");
    scratch.commit_all("Journal with textconv");
    let log = scratch.git(&["log", "-p", "-1", "--", ".journal/db"]);
    assert!(log.contains("+## Seen through textconv"), "{log}");
    assert!(
        log.contains(&format!(".journal/db/{}/", "test-box")),
        "{log}"
    );
    let _ = MACHINE;
}

#[test]
fn staged_parts_are_frozen_even_during_a_squash_merge() {
    let scratch = Scratch::new();
    scratch.git(&["switch", "-qc", "feature"]);
    let part = scratch.add("s1", "Feature", "feature work");
    scratch.commit_all("Feature");
    scratch.git(&["switch", "-qc", "stacked"]);
    scratch.add("s1", "More", "stacked work");
    scratch.commit_all("Stacked");
    scratch.git(&["switch", "-q", "main"]);
    scratch.git(&["merge", "--squash", "feature"]);
    let staged = fs::read(scratch.repo.join(&part)).unwrap();
    assert_ne!(scratch.add("s1", "Merge", "merge notes"), part);
    assert_eq!(fs::read(scratch.repo.join(part)).unwrap(), staged);
    scratch.commit_all("Squash");
    scratch.git(&["merge", "--no-edit", "stacked"]);
    assert_eq!(scratch.ok("read", &["--titles"], "").lines().count(), 3);
}

#[test]
fn sessions_with_the_same_file_spelling_stay_separate() {
    let scratch = Scratch::new();
    let first = scratch.add("a/b", "One", "first");
    let second = scratch.add("a_b", "Two", "second");
    assert_ne!(first, second);
    assert_eq!(scratch.add("a/b", "Three", "third"), first);
    assert_eq!(scratch.add("a_b", "Four", "fourth"), second);
}

#[cfg(unix)]
#[test]
fn git_failure_does_not_make_a_committed_part_writable() {
    use std::os::unix::fs::PermissionsExt;
    let scratch = Scratch::new();
    let part = scratch.repo.join(scratch.add("s1", "One", "first"));
    scratch.commit_all("One");
    let original = fs::read(&part).unwrap();
    let git = scratch.bin.join("git");
    fs::write(
        &git,
        r#"#!/bin/sh
if [ "$3" = rev-parse ] && [ "$4" = --quiet ]; then
    echo 'git lookup failed' >&2
    exit 128
fi
PATH=${PATH#*:}
exec git "$@"
"#,
    )
    .unwrap();
    fs::set_permissions(&git, fs::Permissions::from_mode(0o755)).unwrap();
    let mut add = scratch.command(scratch.bin.join("journal"));
    add.arg("add").env(
        "PATH",
        format!(
            "{}:{}",
            scratch.bin.display(),
            std::env::var("PATH").unwrap()
        ),
    );
    let output = scratch.finish(
        add,
        "agent: codex\nsession: s1\nkind: note\ntitle: Two\n\nsecond\n",
    );
    assert!(!output.status.success());
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("git lookup failed")
    );
    assert_eq!(fs::read(part).unwrap(), original);
    assert_eq!(scratch.parts().len(), 1);
}

#[test]
fn imports_from_two_directories_use_distinct_ids_and_retry_cleanly() {
    let scratch = Scratch::new();
    for (folder, title) in [("first", "One"), ("second", "Two")] {
        scratch.commit_file(
            &format!("{folder}/2026/01/01.md"),
            &format!("## {title}\n\nBody.\n"),
            title,
        );
        let args = ["import-markdown", folder];
        assert!(scratch.ok("journal", &args, "").starts_with("imported 1"));
        assert!(scratch.ok("journal", &args, "").starts_with("nothing new"));
    }
    assert_eq!(
        scratch
            .ok("read", &["2026-01-01", "--titles"], "")
            .lines()
            .count(),
        2
    );
}

#[test]
fn incomplete_index_cannot_authorize_an_import() {
    let scratch = Scratch::new();
    scratch.commit_file("old/2026/01/01.md", "## One\n\nBody.\n", "Source");
    let args = ["import-markdown", "old"];
    scratch.ok("journal", &args, "");
    scratch.commit_all("Imported");
    let part = scratch
        .repo
        .join(".journal/db")
        .join(MACHINE)
        .join(&scratch.parts()[0]);
    let original = fs::read(&part).unwrap();
    fs::write(&part, b"unreadable database").unwrap();
    assert!(scratch.fails("journal", &args, "").contains("skipping"));
    assert_eq!(scratch.parts().len(), 1);
    fs::write(part, original).unwrap();
    assert!(scratch.ok("journal", &args, "").starts_with("nothing new"));
}

#[test]
fn a_surviving_duplicate_returns_when_the_selected_part_goes_away() {
    let scratch = Scratch::new();
    let part = scratch
        .repo
        .join(scratch.add("s1", "Original", "surviving"));
    let other = scratch.repo.join(".journal/db/other/s1-0000abcd.db");
    scratch.ok("read", &[], "");
    fs::create_dir_all(other.parent().unwrap()).unwrap();
    fs::copy(&part, &other).unwrap();
    assert_eq!(scratch.ok("read", &["--titles"], "").lines().count(), 1);
    fs::remove_file(part).unwrap();
    assert!(
        scratch
            .ok("search", &["surviving"], "")
            .contains("Original")
    );
    fs::remove_file(other).unwrap();
    assert_eq!(
        scratch.ok("search", &["surviving"], "").trim(),
        "no entries match"
    );
}

#[test]
fn vocabulary_tracks_appends_and_removals_like_a_cold_index() {
    let scratch = Scratch::new();
    scratch.add("s1", "sunlight", "body");
    let expected = scratch.ok("search", &["sunlights"], "");
    let stale = "sunlighta sunlightb sunlightc";
    let part = scratch.add("s2", stale, stale);
    scratch.ok("search", &["sunlights"], "");
    scratch.add("s2", "Second", "body");
    scratch.ok("read", &[], "");
    fs::remove_file(scratch.repo.join(part)).unwrap();
    assert_eq!(scratch.ok("search", &["sunlights"], ""), expected);
}

#[test]
fn cache_corruption_after_open_is_rebuilt() {
    use std::io::{Seek, SeekFrom, Write};
    let scratch = Scratch::new();
    scratch.add("s1", "Original", "body");
    let expected = scratch.ok("read", &[], "");
    let cache = scratch.repo.join(".journal/cache/index.db");
    let connection = rusqlite::Connection::open(&cache).unwrap();
    let page: u32 = connection
        .query_row(
            "SELECT rootpage FROM sqlite_schema WHERE name='folders'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    let size: u32 = connection
        .query_row("PRAGMA page_size", [], |row| row.get(0))
        .unwrap();
    drop(connection);
    let mut file = fs::OpenOptions::new().write(true).open(cache).unwrap();
    file.seek(SeekFrom::Start(u64::from(page - 1) * u64::from(size)))
        .unwrap();
    file.write_all(&[0; 32]).unwrap();
    drop(file);
    assert_eq!(scratch.ok("read", &[], ""), expected);
}

#[test]
fn ambiguous_eight_digit_prefix_offers_usable_ids() {
    let scratch = Scratch::new();
    let part = scratch.add("s1", "One", "body");
    let connection = rusqlite::Connection::open(scratch.repo.join(part)).unwrap();
    connection.execute_batch("INSERT INTO entries SELECT substr(id,1,8) || '111111111111111111111111', created_at, day, agent, model, session, branch, head, kind, 'Two', body FROM entries").unwrap();
    let prefix: String = connection
        .query_row("SELECT substr(id,1,8) FROM entries LIMIT 1", [], |row| {
            row.get(0)
        })
        .unwrap();
    drop(connection);
    let message = scratch.fails("read", &["--id", &prefix], "");
    let choices: Vec<_> = message
        .lines()
        .skip(1)
        .map(|line| line.split_whitespace().next().unwrap())
        .collect();
    assert_eq!(choices.len(), 2);
    for id in choices {
        assert!(scratch.ok("read", &["--id", id], "").starts_with("## "));
    }
}

#[test]
fn plain_setup_leaves_agent_files_alone() {
    let scratch = Scratch::new();
    scratch.ok("journal", &["setup"], "");
    for path in [".claude", ".codex", ".agents", ".gitignore"] {
        assert!(!scratch.repo.join(path).exists(), "{path}");
    }
}

#[test]
fn claude_setup_upgrades_an_earlier_version_and_removes_only_its_end_hook() {
    let scratch = Scratch::new();
    let skill = scratch.repo.join(".claude/skills/journal/SKILL.md");
    fs::create_dir_all(skill.parent().unwrap()).unwrap();
    fs::write(&skill, include_str!("fixtures/journal-skill-67aae1c.md")).unwrap();
    let ignore = scratch.repo.join(".gitignore");
    let original = b"# caf\xe9\nprivate/";
    fs::write(&ignore, original).unwrap();
    // The asynchronous end hook of the first version, then the synchronous one.
    let earlier = [
        r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal" --model sonnet >> "${TMPDIR:-/tmp}/agent-journal-repo.log" 2>&1; fi; exit 0"#,
        r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal" --model sonnet >/dev/null || { journal_status=$?; echo "Claude /journal failed (exit $journal_status)" >&2; exit "$journal_status"; }; fi"#,
    ];
    let hook = |command: &str| json!({"type": "command", "command": command});
    let local = scratch.repo.join(".claude/settings.local.json");
    fs::write(
        &local,
        json!({
            "permissions": {"allow": ["Bash(make:*)"]},
            "hooks": {"SessionEnd": [
                {"hooks": [hook(earlier[0])]},
                {"hooks": [hook(earlier[1]), hook("scripts/report")]}
            ]}
        })
        .to_string(),
    )
    .unwrap();
    for _ in 0..2 {
        scratch.ok("journal", &["setup", "--claude", "--no-git"], "");
    }
    assert_eq!(
        fs::read_to_string(&skill).unwrap(),
        include_str!("../skills/journal/SKILL.md")
    );
    let settings = fs::read_to_string(scratch.repo.join(".claude/settings.json")).unwrap();
    assert_eq!(settings.matches("claude-hook").count(), 2, "{settings}");
    let kept: serde_json::Value = serde_json::from_slice(&fs::read(&local).unwrap()).unwrap();
    assert_eq!(
        kept,
        json!({
            "permissions": {"allow": ["Bash(make:*)"]},
            "hooks": {"SessionEnd": [{"hooks": [hook("scripts/report")]}]}
        })
    );
    assert_eq!(fs::read(ignore).unwrap(), original);

    // With nothing else beside it, the end hook leaves no empty lists behind.
    fs::write(
        &local,
        json!({"hooks": {"SessionEnd": [{"hooks": [hook(earlier[1])]}]}}).to_string(),
    )
    .unwrap();
    scratch.ok("journal", &["setup", "--claude", "--no-git"], "");
    assert_eq!(fs::read_to_string(&local).unwrap(), "{}\n");
}

struct Agent {
    flag: &'static str,
    settings: &'static str,
    skills: &'static str,
    untouched: &'static [&'static str],
    hook: &'static str,
    name: &'static str,
}

#[test]
fn claude_setup_registers_only_its_own_hooks_and_verifies_the_session() {
    registers_only_its_own_hooks_and_verifies_the_session(&Agent {
        flag: "--claude",
        settings: ".claude/settings.json",
        skills: ".claude/skills",
        untouched: &[".codex", ".agents", ".claude/settings.local.json"],
        hook: "claude-hook",
        name: "claude",
    });
}

#[test]
fn codex_setup_registers_only_its_own_hooks_and_verifies_the_session() {
    registers_only_its_own_hooks_and_verifies_the_session(&Agent {
        flag: "--codex",
        settings: ".codex/hooks.json",
        skills: ".agents/skills",
        untouched: &[".claude"],
        hook: "codex-hook",
        name: "codex",
    });
}

fn registers_only_its_own_hooks_and_verifies_the_session(agent: &Agent) {
    let scratch = Scratch::new();
    let settings = scratch.repo.join(agent.settings);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"custom"}]}]}}"#,
    )
    .unwrap();
    for _ in 0..2 {
        scratch.ok("journal", &["setup", agent.flag], "");
    }
    let json: serde_json::Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    assert_eq!(json["hooks"]["SessionStart"].as_array().unwrap().len(), 2);
    assert_eq!(
        json["hooks"]["SessionStart"][0]["hooks"][0]["command"],
        "custom"
    );
    let end = &json["hooks"]["SessionEnd"];
    assert_eq!(end.as_array().unwrap().len(), 1);
    assert_eq!(end[0]["hooks"][0]["timeout"], 3);
    assert!(
        end[0]["hooks"][0]["command"]
            .as_str()
            .unwrap()
            .contains(agent.hook)
    );
    for untouched in agent.untouched {
        assert!(!scratch.repo.join(untouched).exists(), "{untouched}");
    }
    for skill in ["journal", "journal-read", "journal-search"] {
        assert!(
            scratch
                .repo
                .join(agent.skills)
                .join(skill)
                .join("SKILL.md")
                .is_file()
        );
    }
    let start = scratch.ok(
        "journal",
        &[agent.hook],
        r#"{"hook_event_name":"SessionStart","session_id":"thread-9","transcript_path":null}"#,
    );
    let json: serde_json::Value = serde_json::from_str(&start).unwrap();
    let context = json["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert!(context.contains("thread-9") && context.contains(&format!("agent: {}", agent.name)));
    let event =
        r#"{"hook_event_name":"SessionEnd","session_id":"thread-9","transcript_path":"unused"}"#;
    let missing = scratch.run("journal", &[agent.hook], event);
    assert!(missing.status.success());
    assert!(
        String::from_utf8(missing.stderr)
            .unwrap()
            .contains("no journal entry")
    );
    assert!(scratch.parts().is_empty());
    scratch.ok(
        "journal",
        &["add"],
        &format!(
            "agent: {}\nsession: thread-9\nkind: fix\ntitle: One\n\nWork.\n",
            agent.name
        ),
    );
    let present = scratch.run("journal", &[agent.hook], event);
    assert!(present.status.success() && present.stderr.is_empty());
    assert!(!scratch.repo.join(".journal/cache/index.db").exists());
    assert!(
        scratch
            .fails(
                "journal",
                &[agent.hook],
                r#"{"hook_event_name":"SessionEnd"}"#
            )
            .contains("session_id")
    );
}

#[test]
fn claude_hooks_run_through_sh_from_a_subdirectory() {
    // Claude Code runs hooks in sh, and in Git Bash on Windows: there the command picks the .exe.
    let scratch = Scratch::new();
    common::install_tools(
        &scratch
            .repo
            .join(".journal/bin")
            .join(agent_journal::repo::paths::OS_FOLDER),
    );
    scratch.ok("journal", &["setup", "--claude", "--no-git"], "");
    let settings: serde_json::Value =
        serde_json::from_slice(&fs::read(scratch.repo.join(".claude/settings.json")).unwrap())
            .unwrap();
    let run_hook = |event: &str| {
        let mut command = scratch.command("sh");
        command
            .current_dir(scratch.repo.join(".journal"))
            .arg("-c")
            .arg(
                settings["hooks"][event][0]["hooks"][0]["command"]
                    .as_str()
                    .unwrap(),
            );
        scratch.finish(
            command,
            &json!({"hook_event_name": event, "session_id": "s-7"}).to_string(),
        )
    };
    let start = run_hook("SessionStart");
    assert!(
        start.status.success(),
        "{}",
        String::from_utf8_lossy(&start.stderr)
    );
    assert!(String::from_utf8(start.stdout).unwrap().contains("s-7"));
    assert!(run_hook("SessionEnd").status.success());
    scratch.ok(
        "journal",
        &["add"],
        "agent: claude\nsession: s-7\nkind: note\ntitle: Test\n\nBody\n",
    );
    let end = run_hook("SessionEnd");
    assert!(
        end.status.success() && end.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&end.stderr)
    );
}

#[test]
fn journal_refuses_to_write_ignored_parts() {
    let scratch = Scratch::new();
    fs::write(scratch.repo.join(".gitignore"), "*.db\n").unwrap();
    let message = scratch.fails(
        "journal",
        &["add"],
        "agent: codex\nkind: fix\ntitle: One\n\nWork.\n",
    );
    assert!(message.contains("git ignores"), "{message}");
    assert!(scratch.parts().is_empty());
}

#[test]
fn setup_preserves_unrelated_skills() {
    let scratch = Scratch::new();
    let file = scratch.repo.join(".agents/skills/journal/SKILL.md");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, "A different team's private workflow").unwrap();
    assert!(
        scratch
            .fails("journal", &["setup", "--codex"], "")
            .contains("SKILL.md")
    );
    assert_eq!(
        fs::read_to_string(file).unwrap(),
        "A different team's private workflow"
    );
    assert!(!scratch.repo.join(".codex/hooks.json").exists());
}

#[test]
fn uncommitted_headings_use_the_file_day_and_old_imports_stay_idempotent() {
    let scratch = Scratch::new();
    let path = "old/2026/01/01.md";
    scratch.commit_file(path, "# Day\n", "Source");
    fs::write(scratch.repo.join(path), "# Day\n\n## One\n\nBody.\n").unwrap();
    let args = ["import-markdown", "old"];
    scratch.ok("journal", &args, "");
    let day = scratch.ok("read", &["2026-01-01"], "");
    assert!(day.contains("2026-01-01 00:00"), "{day}");
    let part = scratch
        .repo
        .join(".journal/db")
        .join(MACHINE)
        .join(&scratch.parts()[0]);
    let connection = rusqlite::Connection::open(part).unwrap();
    let legacy = uuid::Uuid::new_v5(
        &uuid::Uuid::NAMESPACE_URL,
        b"agent-journal:markdown-import:2026/01/01.md#0",
    )
    .simple()
    .to_string();
    // Model a pre-upgrade journal without changing the imported content.
    connection
        .execute_batch("DROP TRIGGER entries_no_update")
        .unwrap();
    connection
        .execute("UPDATE entries SET id = ?1", [&legacy])
        .unwrap();
    drop(connection);
    scratch.commit_all("Legacy import");
    assert!(scratch.ok("journal", &args, "").starts_with("nothing new"));
    scratch.commit_file(
        "other/2026/01/01.md",
        "## Different\n\nContent.\n",
        "Other source",
    );
    assert!(
        scratch
            .ok("journal", &["import-markdown", "other"], "")
            .starts_with("imported 1")
    );
}

#[test]
fn a_word_also_finds_the_longer_words_that_hold_it() {
    let scratch = Scratch::new();
    scratch.add("s1", "Delivery", "Two webhooks retry and back off.");
    scratch.add("s2", "Fragments", "The word hook on its own.");
    let found = scratch.ok("search", &["hook"], "");
    assert!(
        found.contains("Delivery") && found.contains("Fragments"),
        "{found}"
    );
    assert!(!found.contains('→'), "{found}");
}

#[test]
fn merge_leaves_one_file_with_every_entry_and_its_machine() {
    let scratch = Scratch::new();
    scratch.add("s1", "Committed", "first body");
    scratch.commit_all("Journal");
    scratch.add("s1", "Uncommitted", "second body");
    scratch.git(&["config", "agent-journal.machine", "other-mac"]);
    scratch.ok(
        "journal",
        &["add"],
        "agent: codex\nsession: s2\nkind: fix\ntitle: Elsewhere\ntopic: b\ntopic: a\ncommit: HEAD\n\nthird body\n",
    );
    scratch.git(&["config", "agent-journal.machine", MACHINE]);
    let before = scratch.ok("read", &[], "");
    assert!(before.contains("other-mac"), "{before}");

    let printed = scratch.ok("journal", &["merge"], "");
    assert!(
        printed.contains("merged 3 entries from 3 files"),
        "{printed}"
    );
    let merged = scratch.parts();
    assert_eq!(merged.len(), 1);
    assert!(merged[0].starts_with("merged-"), "{merged:?}");
    let other = scratch.repo.join(".journal/db/other-mac");
    assert_eq!(fs::read_dir(other).unwrap().count(), 0);
    assert_eq!(scratch.ok("read", &[], ""), before);
    assert!(scratch.ok("search", &["third"], "").contains("Elsewhere"));

    assert!(
        scratch
            .ok("journal", &["merge"], "")
            .contains("nothing to merge")
    );
    assert_eq!(scratch.parts(), merged);

    // Merging again, on another machine, keeps the machines the first merge recorded.
    scratch.commit_all("Merge the journal");
    scratch.add("s1", "Later", "fourth body");
    let before = scratch.ok("read", &[], "");
    scratch.git(&["config", "agent-journal.machine", "third-mac"]);
    scratch.ok("journal", &["merge"], "");
    assert!(scratch.parts().is_empty());
    assert_eq!(scratch.ok("read", &[], ""), before);
}

#[test]
fn a_merged_session_still_counts_as_recorded() {
    let scratch = Scratch::new();
    scratch.add("s1", "One", "body");
    scratch.add("s2", "Two", "body");
    scratch.ok("journal", &["merge"], "");
    let event = r#"{"hook_event_name":"SessionEnd","session_id":"s1"}"#;
    let output = scratch.run("journal", &["claude-hook"], event);
    assert!(output.status.success());
    assert_eq!(String::from_utf8(output.stderr).unwrap(), "");
}

#[test]
fn merge_drops_identical_copies_but_deletes_nothing_when_copies_differ_or_cannot_be_read() {
    let scratch = Scratch::new();
    let part = scratch.repo.join(scratch.add("s1", "One", "body"));
    let folder = scratch.repo.join(".journal/db/other");
    fs::create_dir_all(&folder).unwrap();
    let copy = folder.join("s1-0000abcd.db");

    fs::write(
        &copy,
        "not a database, though long enough to be read as one",
    )
    .unwrap();
    let error = scratch.fails("journal", &["merge"], "");
    assert!(error.contains("nothing merged"), "{error}");
    assert!(part.exists() && copy.exists());

    fs::copy(&part, &copy).unwrap();
    let connection = rusqlite::Connection::open(&copy).unwrap();
    connection
        .execute_batch("DROP TRIGGER entries_no_update; UPDATE entries SET title = 'Changed';")
        .unwrap();
    drop(connection);
    let error = scratch.fails("journal", &["merge"], "");
    assert!(error.contains("differs from its copy"), "{error}");
    assert!(part.exists() && copy.exists());
    assert_eq!(scratch.parts().len(), 1);

    fs::copy(&part, &copy).unwrap();
    let printed = scratch.ok("journal", &["merge"], "");
    assert!(
        printed.contains("merged 1 entries from 2 files"),
        "{printed}"
    );
    assert!(!part.exists() && !copy.exists());
}

#[test]
fn entries_added_during_a_merge_are_kept() {
    const WRITERS: usize = 4;
    const ENTRIES_EACH: usize = 8;
    let scratch = Scratch::new();
    std::thread::scope(|scope| {
        for writer in 0..WRITERS {
            let scratch = &scratch;
            scope.spawn(move || {
                for index in 0..ENTRIES_EACH {
                    scratch.add(&format!("s{writer}"), &format!("Entry {index}"), "body");
                }
            });
        }
        for _ in 0..ENTRIES_EACH {
            scratch.ok("journal", &["merge"], "");
        }
    });
    scratch.ok("journal", &["merge"], "");
    assert_eq!(scratch.parts().len(), 1);
    assert_eq!(
        scratch.ok("read", &["--titles"], "").lines().count(),
        WRITERS * ENTRIES_EACH
    );
}
