//! A scratch repository with the three tools, isolated from the user's git config.
#![allow(dead_code)]

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

pub const MACHINE: &str = "test-mac";

pub struct Scratch {
    pub dir: tempfile::TempDir,
    pub repo: PathBuf,
    pub bin: PathBuf,
    pub global: PathBuf,
}

pub fn tool_file(folder: &Path, tool: &str) -> PathBuf {
    folder.join(format!("{tool}{}", std::env::consts::EXE_SUFFIX))
}

pub fn install_tools(folder: &Path) {
    fs::create_dir_all(folder).unwrap();
    for tool in ["journal", "read", "search"] {
        fs::copy(env!("CARGO_BIN_EXE_journal"), tool_file(folder, tool)).unwrap();
    }
}

impl Scratch {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        install_tools(&bin);
        let global = dir.path().join("gitconfig");
        fs::write(&global, "").unwrap();
        let repo = dir.path().join("repo");
        fs::create_dir(&repo).unwrap();
        let scratch = Scratch {
            dir,
            repo,
            bin,
            global,
        };
        scratch.git(&["init", "-q", "-b", "main"]);
        scratch.git(&["config", "user.name", "Test"]);
        scratch.git(&["config", "user.email", "test@example.com"]);
        scratch.git(&["config", "agent-journal.machine", MACHINE]);
        scratch.commit_file("readme.txt", "first", "First commit");
        // As a deployment leaves it: the cache stays out of git.
        scratch.commit_file(
            ".journal/.gitignore",
            "cache/\n*.db-journal\n",
            "Journal ignores",
        );
        scratch
    }

    pub fn command(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        // A private HOME keeps the user's global ignore file and config out of the test.
        command
            .current_dir(&self.repo)
            .env("HOME", self.dir.path())
            .env("XDG_CONFIG_HOME", self.dir.path().join("config"))
            .env("GIT_CONFIG_GLOBAL", &self.global)
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }

    pub fn finish(&self, mut command: Command, stdin: &str) -> Output {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child
            .stdin
            .take()
            .unwrap()
            .write_all(stdin.as_bytes())
            .unwrap();
        child.wait_with_output().unwrap()
    }

    pub fn git(&self, args: &[&str]) -> String {
        let mut command = self.command("git");
        command.args(args);
        let output = self.finish(command, "");
        assert!(
            output.status.success(),
            "git {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn run(&self, tool: &str, args: &[&str], stdin: &str) -> Output {
        let mut command = self.command(tool_file(&self.bin, tool));
        command.args(args);
        self.finish(command, stdin)
    }

    pub fn ok(&self, tool: &str, args: &[&str], stdin: &str) -> String {
        let output = self.run(tool, args, stdin);
        assert!(
            output.status.success(),
            "{tool} {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8(output.stdout).unwrap()
    }

    pub fn fails(&self, tool: &str, args: &[&str], stdin: &str) -> String {
        let output = self.run(tool, args, stdin);
        assert!(!output.status.success(), "{tool} {args:?} should fail");
        String::from_utf8(output.stderr).unwrap()
    }

    /// Adds an entry and returns the part file it went to, relative to the repository.
    pub fn add(&self, session: &str, title: &str, body: &str) -> String {
        let entry =
            format!("agent: claude\nsession: {session}\nkind: note\ntitle: {title}\n\n{body}\n");
        let printed = self.ok("journal", &["add"], &entry);
        printed
            .lines()
            .next()
            .and_then(|line| line.split(" to ").nth(1))
            .unwrap()
            .to_string()
    }

    pub fn commit_file(&self, path: &str, text: &str, message: &str) {
        let file = self.repo.join(path);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
        self.git(&["add", path]);
        self.git(&["commit", "-q", "-m", message]);
    }

    pub fn commit_all(&self, message: &str) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "-m", message]);
    }

    pub fn parts(&self) -> Vec<String> {
        let folder = self.repo.join(".journal/db").join(MACHINE);
        let mut names: Vec<String> = match fs::read_dir(folder) {
            Ok(items) => items
                .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => Vec::new(),
        };
        names.sort();
        names
    }
}
