#![cfg(unix)]

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use common::Scratch;
use serde_json::{Value, json};

fn executable(path: &Path, script: &str) {
    fs::write(path, script).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// build.sh's dist/ beside the scripts, with this build's tools as every OS's binaries.
fn dist(scratch: &Scratch) {
    for os in ["macos", "linux", "windows"] {
        let dest = scratch.dir.path().join("dist").join(os);
        fs::create_dir_all(&dest).unwrap();
        for tool in ["read", "search", "journal"] {
            let suffix = if os == "windows" { ".exe" } else { "" };
            fs::hard_link(scratch.bin.join(tool), dest.join(format!("{tool}{suffix}"))).unwrap();
        }
    }
}

fn untracked_binaries(scratch: &Scratch) -> usize {
    scratch
        .git(&["ls-files", "--others", "--exclude-standard"])
        .lines()
        .filter(|file| file.starts_with(".journal/bin/"))
        .count()
}

#[test]
fn deployment_overrides_broad_ignores_and_codex_runs_from_subdirectories() {
    let scratch = Scratch::new();
    let folder = scratch.dir.path();
    let deploy = folder.join("deploy.sh");
    executable(&deploy, include_str!("../deploy.sh"));
    executable(&folder.join("install.sh"), include_str!("../install.sh"));
    executable(&folder.join("build.sh"), "#!/bin/sh\nexit 0\n");
    dist(&scratch);
    fs::write(scratch.repo.join(".gitignore"), "bin/\n*.exe\n*.db\n").unwrap();
    scratch.git(&["config", "agent-journal.machine", "cache"]);
    for _ in 0..2 {
        let output = scratch
            .command(&deploy)
            .arg(&scratch.repo)
            .arg("--codex")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let rules = fs::read_to_string(scratch.repo.join(".journal/.gitignore")).unwrap();
    assert_eq!(rules.matches("# agent-journal tracked files").count(), 1);
    let hook: Value =
        serde_json::from_slice(&fs::read(scratch.repo.join(".codex/hooks.json")).unwrap()).unwrap();
    let run_hook = |event: &str| {
        let mut command = scratch.command("sh");
        command
            .current_dir(scratch.repo.join(".journal"))
            .arg("-c")
            .arg(
                hook["hooks"][event][0]["hooks"][0]["command"]
                    .as_str()
                    .unwrap(),
            );
        scratch.finish(
            command,
            &json!({"hook_event_name":event,"session_id":"test-1"}).to_string(),
        )
    };
    let start = run_hook("SessionStart");
    assert!(
        start.status.success(),
        "{}",
        String::from_utf8_lossy(&start.stderr)
    );
    assert!(String::from_utf8(start.stdout).unwrap().contains("test-1"));
    scratch.ok(
        "journal",
        &["add"],
        "agent: codex\nsession: test-1\nkind: note\ntitle: Test\n\nBody\n",
    );
    let end = run_hook("SessionEnd");
    assert!(end.status.success() && end.stderr.is_empty());
    scratch.ok("read", &[], "");
    let files = scratch.git(&["ls-files", "--others", "--exclude-standard"]);
    assert_eq!(untracked_binaries(&scratch), 9, "{files}");
    assert!(files.contains(".journal/db/cache/test-1-"), "{files}");
    assert!(!files.contains(".journal/cache/"), "{files}");
    assert!(!files.contains(".claude/"), "{files}");
}

#[test]
fn a_release_installs_only_the_archive_it_was_packed_with() {
    let scratch = Scratch::new();
    let folder = scratch.dir.path();
    executable(&folder.join("package.sh"), include_str!("../package.sh"));
    executable(&folder.join("install.sh"), include_str!("../install.sh"));
    dist(&scratch);
    let package = scratch
        .command(folder.join("package.sh"))
        .arg("9.9.9")
        .output()
        .unwrap();
    assert!(
        package.status.success(),
        "{}",
        String::from_utf8_lossy(&package.stderr)
    );
    // Laid out as the download URL is: <releases>/v<version>/<archive>.
    let releases = folder.join("releases");
    let published = releases.join("v9.9.9/agent-journal-9.9.9.tar.gz");
    fs::create_dir_all(published.parent().unwrap()).unwrap();
    let archive = folder.join("release/agent-journal-9.9.9.tar.gz");
    let mut tampered = fs::read(&archive).unwrap();
    tampered.push(0);
    fs::write(&published, tampered).unwrap();
    let install = || {
        scratch
            .command(folder.join("release/install.sh"))
            .arg(&scratch.repo)
            .env(
                "AGENT_JOURNAL_RELEASES",
                format!("file://{}", releases.display()),
            )
            .output()
            .unwrap()
    };

    let refused = install();
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("does not match the checksum"),
        "{}",
        String::from_utf8_lossy(&refused.stderr)
    );
    assert!(!scratch.repo.join(".journal/bin").exists());

    fs::copy(&archive, &published).unwrap();
    let installed = install();
    assert!(
        installed.status.success(),
        "{}",
        String::from_utf8_lossy(&installed.stderr)
    );
    assert_eq!(untracked_binaries(&scratch), 9);
}

#[test]
fn claude_setup_upgrades_the_old_hook_and_propagates_child_failure() {
    let scratch = Scratch::new();
    let settings = scratch.repo.join(".claude/settings.local.json");
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    let old = r#"if [ -z "$CLAUDE_JOURNAL_HOOK" ]; then CLAUDE_JOURNAL_HOOK=1 claude -p "/journal" --model sonnet >> "${TMPDIR:-/tmp}/agent-journal-repo.log" 2>&1; fi; exit 0"#;
    fs::write(
        &settings,
        json!({"hooks":{"SessionEnd":[{"hooks":[{"type":"command","command":old,"async":true}]}]}})
            .to_string(),
    )
    .unwrap();
    scratch.ok(
        "journal",
        &["setup", "--claude", "--no-git", "--no-machine"],
        "",
    );
    let hooks: Value = serde_json::from_slice(&fs::read(settings).unwrap()).unwrap();
    let groups = &hooks["hooks"]["SessionEnd"];
    assert_eq!(groups.as_array().unwrap().len(), 1);
    let hook = &groups[0]["hooks"][0];
    assert_ne!(hook["async"], true);
    executable(
        &scratch.bin.join("claude"),
        r#"#!/bin/sh
[ "$CLAUDE_JOURNAL_HOOK" = 1 ] || exit 11
[ "$2" = /journal ] || exit 12
read -r event
[ "$event" = test-event ] || exit 13
exit 17
"#,
    );
    let mut command = scratch.command("/bin/sh");
    command
        .arg("-c")
        .arg(hook["command"].as_str().unwrap())
        .env_remove("CLAUDE_JOURNAL_HOOK")
        .env("PATH", &scratch.bin);
    let output = scratch.finish(command, "test-event\n");
    assert_eq!(output.status.code(), Some(17));
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed (exit 17)")
    );
    let mut nested = scratch.command("/bin/sh");
    nested
        .arg("-c")
        .arg(hook["command"].as_str().unwrap())
        .env("CLAUDE_JOURNAL_HOOK", "1")
        .env("PATH", &scratch.bin);
    assert!(nested.status().unwrap().success());
}
