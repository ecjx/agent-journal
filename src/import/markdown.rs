//! Reading a Markdown journal: its day files, their `## ` sections, and the commits a section names.

use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use crate::entry::time;

pub struct DayFile {
    pub path: PathBuf,
    pub relative: String,
    pub day: String,
}

pub struct Section {
    pub line: usize,
    pub title: String,
    pub body: String,
}

fn children(dir: &Path) -> Result<Vec<(String, PathBuf)>> {
    let mut found = Vec::new();
    for item in fs::read_dir(dir).with_context(|| format!("cannot list {}", dir.display()))? {
        let item = item?;
        found.push((item.file_name().to_string_lossy().into_owned(), item.path()));
    }
    found.sort();
    Ok(found)
}

fn is_digits(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn day_files(dir: &Path) -> Result<Vec<DayFile>> {
    let mut files = Vec::new();
    for (year, year_path) in children(dir)? {
        if !is_digits(&year, 4) || !year_path.is_dir() {
            continue;
        }
        for (month, month_path) in children(&year_path)? {
            if !is_digits(&month, 2) || !month_path.is_dir() {
                continue;
            }
            for (name, path) in children(&month_path)? {
                let Some(day) = name.strip_suffix(".md").filter(|day| is_digits(day, 2)) else {
                    continue;
                };
                let date = format!("{year}-{month}-{day}");
                time::parse_day(&date)
                    .with_context(|| format!("{} is not a date", path.display()))?;
                files.push(DayFile {
                    path,
                    relative: format!("{year}/{month}/{name}"),
                    day: date,
                });
            }
        }
    }
    Ok(files)
}

/// The `## ` sections of a day file, ignoring headings inside code fences.
pub fn sections(text: &str) -> Vec<Section> {
    let mut found = Vec::new();
    let mut current: Option<(usize, String, Vec<&str>)> = None;
    let mut fence: Option<&str> = None;
    for (index, line) in text.lines().enumerate() {
        let trimmed = line.trim_start_matches(' ');
        if fence.is_none()
            && let Some(title) = line.strip_prefix("## ")
        {
            if let Some(section) = current.take() {
                found.push(finish(section));
            }
            current = Some((index + 1, title.trim().to_string(), Vec::new()));
            continue;
        }
        if line.len() - trimmed.len() <= 3
            && let Some(marker @ ('`' | '~')) = trimmed.chars().next()
        {
            let rest = trimmed.trim_start_matches(marker);
            let run = &trimmed[..trimmed.len() - rest.len()];
            match fence {
                Some(open) if run.starts_with(open) && rest.trim().is_empty() => fence = None,
                None if run.len() >= 3 && (marker != '`' || !rest.contains('`')) => {
                    fence = Some(run)
                }
                _ => {}
            }
        }
        if let Some((_, _, lines)) = current.as_mut() {
            lines.push(line);
        }
    }
    if let Some(section) = current.take() {
        found.push(finish(section));
    }
    found
}

fn finish((line, title, mut lines): (usize, String, Vec<&str>)) -> Section {
    // The `---` between one session's sections and the next belongs to neither.
    while lines
        .last()
        .is_some_and(|last| matches!(last.trim(), "" | "---"))
    {
        lines.pop();
    }
    let body = lines.join("\n").trim_start_matches('\n').to_string();
    Section { line, title, body }
}

/// Hex strings inside backticks that may name commits, such as `d1e2f3a4` or `3a5b7c9d..4e6f8a0b`.
pub fn commit_tokens(body: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    for (index, segment) in body.split('`').enumerate() {
        if index % 2 == 0 {
            continue;
        }
        for token in segment.split(|character: char| !character.is_ascii_hexdigit()) {
            let token = token.to_ascii_lowercase();
            if (7..=40).contains(&token.len()) && !tokens.contains(&token) {
                tokens.push(token);
            }
        }
    }
    tokens
}

#[cfg(test)]
mod tests {
    use crate::import::markdown::{commit_tokens, sections};

    #[test]
    fn sections_skip_fenced_headings_and_separators() {
        let text = "# 2026-12-18\n\n## Payments — retries\n\nText `d1e2f3a4`.\n\n```\n## not a heading\n```\n\n---\n\n## Menus\n\nMore.\n";
        let found = sections(text);
        assert_eq!(found.len(), 2);
        assert_eq!(
            (found[0].line, found[0].title.as_str()),
            (3, "Payments — retries")
        );
        assert!(found[0].body.ends_with("```"), "{:?}", found[0].body);
        assert_eq!(found[1].body, "More.");
    }

    #[test]
    fn closing_fences_must_match_the_opening_marker_and_length() {
        let text =
            "## Main\n````md\n```\n## Code\n```\n~~~\n## Still code\n~~~\n````\n## Next\nDone.";
        let found = sections(text);
        assert_eq!(found.len(), 2);
        assert!(found[0].body.contains("## Still code"));
        assert_eq!(found[1].title, "Next");
    }

    #[test]
    fn commit_tokens_split_ranges() {
        assert_eq!(
            commit_tokens("pushed `3a5b7c9d..4e6f8a0b` and `d1e2f3a4`, not `1843` or d1e2f3a4"),
            vec!["3a5b7c9d", "4e6f8a0b", "d1e2f3a4"]
        );
    }
}
