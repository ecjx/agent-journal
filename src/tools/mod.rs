//! The three tools: arguments in, the library's systems called, text out.

pub mod journal;
pub mod read;
mod render;
pub mod search;

use std::path::PathBuf;

use anyhow::Result;

use crate::repo::git;

/// The repository around the working directory, which every tool works on.
fn repository_root() -> Result<PathBuf> {
    git::repo_root(&std::env::current_dir()?)
}
