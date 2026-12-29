//! Where the journal's files sit in a repository, and names that are safe as file names on every OS.

use std::path::{Path, PathBuf};

pub const JOURNAL_DIR: &str = ".journal";

/// The folder under `.journal/bin/` holding this build's binaries.
pub const OS_FOLDER: &str = if cfg!(target_os = "macos") {
    "macos"
} else if cfg!(target_os = "windows") {
    "windows"
} else {
    "linux"
};

pub fn db_dir(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join("db")
}

pub fn machine_dir(root: &Path, machine: &str) -> PathBuf {
    db_dir(root).join(machine)
}

pub fn cache_file(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join("cache").join("index.db")
}

pub fn lock_file(root: &Path) -> PathBuf {
    root.join(JOURNAL_DIR).join("cache").join("write.lock")
}

pub fn tool_path(root: &Path, tool: &str) -> PathBuf {
    root.join(JOURNAL_DIR)
        .join("bin")
        .join(OS_FOLDER)
        .join(format!("{tool}{}", std::env::consts::EXE_SUFFIX))
}

/// A path relative to the repository, with forward slashes as git writes them.
pub fn repo_relative(root: &Path, path: &Path) -> String {
    let relative = path.strip_prefix(root).unwrap_or(path);
    relative
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

/// Characters a file name may hold on every OS; anything else becomes `_`.
pub fn file_safe(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '.' | '_' | '-') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

/// A name as a folder or file name: lowercase letters, digits and single dashes.
pub fn slug(raw: &str) -> Option<String> {
    let mut name = String::new();
    for character in raw.trim().chars().flat_map(char::to_lowercase) {
        if character.is_ascii_lowercase() || character.is_ascii_digit() {
            name.push(character);
        } else if !name.ends_with('-') {
            name.push('-');
        }
    }
    let name = name.trim_matches('-').to_string();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use crate::repo::paths::{file_safe, slug};

    #[test]
    fn machine_names_fold_to_lowercase_and_dashes() {
        assert_eq!(slug("STUDIO-MBP16v3").as_deref(), Some("studio-mbp16v3"));
        assert_eq!(slug("Sam's Mac.local").as_deref(), Some("sam-s-mac-local"));
        assert_eq!(slug(" -- "), None);
    }

    #[test]
    fn file_safe_keeps_uuid_session_ids() {
        let session = "0f5e8c2a-1b2c-4d3e-8f90-123456789abc";
        assert_eq!(file_safe(session), session);
        assert_eq!(file_safe("a/b c"), "a_b_c");
    }
}
