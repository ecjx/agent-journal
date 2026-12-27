# agent-journal

**A searchable, append-only journal of your AI coding-agent sessions, kept in your git repo.**

[![CI](https://github.com/ecjx/agent-journal/actions/workflows/ci.yml/badge.svg)](https://github.com/ecjx/agent-journal/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-BSD--3--Clause-blue.svg)](LICENSE)

Git records what changed. agent-journal records why: what each agent session was asked, decided and tried, linked to its commits.

- **Append-only:** the database refuses edits and deletes
- **No merge conflicts:** one SQLite file per session, one folder per machine
- **Fast search:** words, parts of words, typos, Chinese/Japanese/Korean, topics and commit SHAs, in about 30 ms over 30,000 entries
- **Readable in git:** `git log -p` shows new entries as text
- **Nothing for teammates to install:** the binaries are committed with the journal

**Runs on** macOS (Apple Silicon and Intel), Linux x86_64 and Windows x86_64. Building needs a Mac.

**Works with** Claude Code and Codex (skills and hooks), and any agent or script that can write to stdin.

## Quick start

On macOS, Linux or Windows (Git Bash):

```sh
curl -fsSLO https://github.com/ecjx/agent-journal/releases/latest/download/install.sh
bash install.sh ~/code/my-repo --claude --codex   # flags optional: each agent's skills and hooks
```

`install.sh` refuses an archive whose checksum differs from the one it was released with; `gh attestation verify install.sh -R ecjx/agent-journal` checks that both came from this repository's release workflow.

Then commit what it added to `my-repo`. Each other clone of `my-repo` runs `.journal/bin/<os>/journal setup` once.

## Usage

Agents write through their skills: `/journal` in Claude Code, `$journal` in Codex. By hand:

```sh
# write: headers, a blank line, then the body (journal add --help lists the headers)
.journal/bin/macos/journal add <<'EOF'
agent: claude
kind: fix
title: Payments — webhook retries back off instead of failing
topic: payment webhooks

What was asked, what changed and why, what is still open.
EOF

# read
.journal/bin/macos/read                  # today
.journal/bin/macos/read 2026-12-20       # one day
.journal/bin/macos/read --id <id>        # one entry

# search
.journal/bin/macos/search webhook retries
.journal/bin/macos/search --topic "payment webhooks"
.journal/bin/macos/search --commit <sha>

# merge every journal file into one and delete the merged files
.journal/bin/macos/journal merge
```

On Linux use `.journal/bin/linux/`; on Windows, `.journal\bin\windows\*.exe`.

## What it adds to your repo

```text
.journal/
├── bin/{macos,linux,windows}/   journal, read, search
├── db/<machine>/*.db            one file per session (committed); `journal merge` makes them one
└── cache/                       search index (ignored)
.claude/skills/journal*/         Claude Code skills (--claude)
.claude/settings.json            Claude Code hooks (--claude)
.agents/skills/journal*/         Codex skills (--codex)
.codex/hooks.json                Codex hooks (--codex)
```

## Build and test

On a Mac with [Rust](https://rustup.rs), [uv](https://docs.astral.sh/uv/) and the Xcode command line tools:

```sh
./build.sh                    # every OS, into dist/
./deploy.sh ~/code/my-repo    # build, then install that build (same flags as install.sh)
cargo test
```

> Entries become permanent git history: never record secrets or personal data.

[How it works](docs/how-it-works.md) · [BSD 3-Clause License](LICENSE)
