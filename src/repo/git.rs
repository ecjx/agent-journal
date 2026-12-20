//! git, run as a subprocess: what the journal asks of the repository around it.

use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use anyhow::{Context, Result, bail};

use crate::hex;

fn git(dir: &Path) -> Command {
    let mut command = Command::new("git");
    command.arg("-C").arg(dir);
    command
}

fn run(mut command: Command) -> Result<Output> {
    command
        .stdin(Stdio::null())
        .output()
        .context("cannot run git: is it installed and on PATH?")
}

fn stdout_text(output: &Output) -> Result<String> {
    String::from_utf8(output.stdout.clone()).context("git printed text that is not UTF-8")
}

fn stdout_line(output: &Output) -> Result<String> {
    Ok(stdout_text(output)?.trim_end().to_string())
}

/// A failed git command as an error, with what git said.
fn failure(command: &str, output: &Output) -> anyhow::Error {
    anyhow::anyhow!(
        "{command} failed: {}",
        String::from_utf8_lossy(&output.stderr).trim()
    )
}

pub fn repo_root(cwd: &Path) -> Result<PathBuf> {
    let mut command = git(cwd);
    command.args(["rev-parse", "--show-toplevel"]);
    let output = run(command)?;
    if !output.status.success() {
        bail!("{} is not inside a git repository", cwd.display());
    }
    Ok(PathBuf::from(stdout_line(&output)?))
}

/// The checked-out branch, or `None` on a detached HEAD.
pub fn branch(root: &Path) -> Result<Option<String>> {
    let mut command = git(root);
    command.args(["symbolic-ref", "--quiet", "--short", "HEAD"]);
    let output = run(command)?;
    match output.status.code() {
        Some(0) => Ok(Some(stdout_line(&output)?)),
        Some(1) => Ok(None),
        _ => Err(failure("git symbolic-ref", &output)),
    }
}

/// The full SHA of HEAD, or `None` before the first commit.
pub fn head(root: &Path) -> Result<Option<String>> {
    let mut command = git(root);
    command.args(["rev-parse", "--quiet", "--verify", "HEAD^{commit}"]);
    let output = run(command)?;
    if output.status.success() {
        return Ok(Some(stdout_line(&output)?));
    }
    // An unborn branch has a symbolic HEAD whose target does not exist yet.
    if output.status.code() == Some(1) {
        let mut symbolic = git(root);
        symbolic.args(["symbolic-ref", "--quiet", "HEAD"]);
        let target = run(symbolic)?;
        if !target.status.success() {
            return Err(failure("git symbolic-ref HEAD", &target));
        }
        let mut check = git(root);
        check.args(["show-ref", "--verify", "--quiet", &stdout_line(&target)?]);
        let checked = run(check)?;
        match checked.status.code() {
            Some(1) => return Ok(None),
            Some(0) => {}
            _ => return Err(failure("git show-ref", &checked)),
        }
    }
    Err(failure("git rev-parse HEAD", &output))
}

/// Full commit SHAs for revisions, `None` for any git cannot resolve to a commit; one git process for all.
pub fn resolve_commits(root: &Path, revisions: &[String]) -> Result<Vec<Option<String>>> {
    if revisions.is_empty() {
        return Ok(Vec::new());
    }
    let mut child = git(root)
        .args(["cat-file", "--batch-check=%(objectname) %(objecttype)"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("cannot run git: is it installed and on PATH?")?;
    let mut input = String::new();
    for revision in revisions {
        if revision.contains(['\n', '\r']) {
            bail!("a commit cannot span lines: {revision:?}");
        }
        input.push_str(revision);
        input.push_str("^{commit}\n");
    }
    let mut stdin = child.stdin.take().context("git cat-file has no stdin")?;
    let writer = std::thread::spawn(move || stdin.write_all(input.as_bytes()));
    let output = child.wait_with_output()?;
    writer
        .join()
        .map_err(|_| anyhow::anyhow!("writing to git cat-file panicked"))??;
    if !output.status.success() {
        return Err(failure("git cat-file", &output));
    }
    let text = stdout_text(&output)?;
    let resolved: Vec<Option<String>> = text
        .lines()
        .map(|line| match line.split_once(' ') {
            Some((sha, "commit")) => Some(sha.to_string()),
            _ => None,
        })
        .collect();
    if resolved.len() != revisions.len() {
        bail!(
            "git cat-file answered {} of {} revisions",
            resolved.len(),
            revisions.len()
        );
    }
    Ok(resolved)
}

/// A staged addition can already belong to another branch during a squash merge.
pub fn tracked_names(
    root: &Path,
    head: Option<&str>,
    relative_dir: &str,
) -> Result<HashSet<String>> {
    let mut command = git(root);
    command.args(["ls-files", "--cached", "--", relative_dir]);
    let output = run(command)?;
    if !output.status.success() {
        return Err(failure("git ls-files", &output));
    }
    let mut text = stdout_text(&output)?;
    if let Some(commit) = head {
        let mut command = git(root);
        command.args(["ls-tree", "-r", "--name-only", commit, "--", relative_dir]);
        let output = run(command)?;
        if !output.status.success() {
            return Err(failure("git ls-tree", &output));
        }
        text.push_str(&stdout_text(&output)?);
    }
    Ok(text
        .lines()
        .filter_map(|path| path.rsplit('/').next())
        .map(str::to_string)
        .collect())
}

pub fn config_get(root: &Path, key: &str) -> Result<Option<String>> {
    let mut command = git(root);
    command.args(["config", "--get", key]);
    let output = run(command)?;
    match output.status.code() {
        Some(0) => Ok(Some(stdout_line(&output)?)),
        Some(1) => Ok(None),
        _ => Err(failure(&format!("git config --get {key}"), &output)),
    }
}

pub fn config_set(root: &Path, scope: &str, key: &str, value: &str) -> Result<()> {
    let mut command = git(root);
    command.args(["config", scope, key, value]);
    let output = run(command)?;
    if !output.status.success() {
        return Err(failure(&format!("git config {scope} {key}"), &output));
    }
    Ok(())
}

pub fn is_ignored(root: &Path, relative_path: &str) -> Result<bool> {
    let mut command = git(root);
    command.args(["check-ignore", "--quiet", "--", relative_path]);
    let output = run(command)?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(failure("git check-ignore", &output)),
    }
}

/// The author time (Unix seconds) of each line of a file as blame sees it, or `None` if git cannot blame it.
pub fn blame_times(root: &Path, relative_file: &str) -> Result<Option<Vec<i64>>> {
    let mut command = git(root);
    command.args(["blame", "--porcelain", "--", relative_file]);
    let output = run(command)?;
    if !output.status.success() {
        eprintln!(
            "{}; using the date in the file name",
            failure("git blame", &output)
        );
        return Ok(None);
    }
    let text = String::from_utf8_lossy(&output.stdout);
    let mut author_times: HashMap<String, i64> = HashMap::new();
    let mut current_sha = String::new();
    let mut line_times = Vec::new();
    for line in text.lines() {
        if line.starts_with('\t') {
            line_times.push(author_times.get(&current_sha).copied().unwrap_or(0));
        } else if let Some(time) = line.strip_prefix("author-time ") {
            if !current_sha.bytes().all(|byte| byte == b'0') {
                author_times.insert(
                    current_sha.clone(),
                    time.trim()
                        .parse()
                        .context("invalid git blame author time")?,
                );
            }
        } else if let Some(sha) = line.split(' ').next()
            && sha.len() >= 40
            && hex::is_hex(sha)
        {
            current_sha = sha.to_string();
        }
    }
    Ok(Some(line_times))
}
