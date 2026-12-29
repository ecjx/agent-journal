# How it works

The details behind the [README](../README.md).

An append-only journal of a repository's work with agents, kept inside the repository as SQLite files. It complements git: an entry holds what was asked, decided, tried and why, and points to commits by SHA. It holds no diffs or file lists, and no history of its own: nothing written ever changes.

## The tools

Three tools, built from one library for macOS, Linux and Windows:

| Tool | Does |
|---|---|
| `journal` | the only writer: `add` an entry, `import-markdown` an old journal, `merge` all files into one, `setup` a machine |
| `read` | a day's entries (default today), a session's, one by id |
| `search` | entries by keywords (typos widened), topic or commit SHA |

Each OS has one binary that runs the tool its file is named for. A deployed repository holds three copies per OS (nine files), which git stores as three blobs.

## A deployed repository

| Path | Tracked | Holds |
|---|---|---|
| `.journal/bin/{macos,linux,windows}/` | yes | `journal`, `read`, `search` (`.exe` on Windows) |
| `.journal/db/<machine>/<session>-<8 hex>.db` | yes | one session's entries from one machine (a *part*) |
| `.journal/db/<machine>/merged-<8 hex>.db` | yes | every entry up to a `journal merge`, from all machines |
| `.journal/.gitignore` | yes | ignores `/cache/` and `*.db-journal`, keeps binaries and parts trackable |
| `.journal/cache/index.db` | no | the index `read` and `search` use; derived, rebuilt at will |
| `.claude/skills/journal*/SKILL.md`, `.claude/settings.json` | when selected | Claude Code skills and project hooks |
| `.agents/skills/journal*/SKILL.md`, `.codex/hooks.json` | when selected | Codex skills and project hooks |
| `.gitattributes` block | yes | binaries are binary; parts are not merged, and diff as text |

By default, `journal setup` configures the machine name (`git config --global agent-journal.machine`) and local text conversion (`diff.agent-journal.textconv`) so `git log -p` shows entries. Use `--no-machine` or `--no-git` to skip either step. Agent integrations are opt-in.

## Agent setup

Run the deployed binary from the repository, for example `.journal/bin/macos/journal setup --codex`. The flags can be combined. Omitting a flag leaves that agent's existing setup unchanged.

- `--codex` installs three skills and [Codex project hooks](https://learn.chatgpt.com/docs/hooks). Review and trust the hooks in `/hooks`. At `SessionStart`, Codex receives the session id and instructions to use `$journal` before finishing substantive work. The synchronous `SessionEnd` check looks for that session's Codex entries directly in this machine's parts. It warns on stderr if none exist, which is normal for questions-only sessions. It never reads the transcript, starts another model or writes a placeholder. The hook has a three-second budget.
- `--claude` does the same for Claude Code: three skills and [project hooks](https://code.claude.com/docs/en/hooks) in `.claude/settings.json`. At `SessionStart`, Claude receives the session id and instructions to use `/journal` before finishing substantive work. The `SessionEnd` check warns on stderr when that session has no Claude entries on this machine. It exits with code 0, so Claude Code does not report a questions-only session as a failed hook; it does not show the user the warning either. Claude Code runs both hooks in `sh`, and in Git Bash on Windows. Neither hook starts another model. Rerunning setup removes the `claude -p "/journal"` end hook that earlier versions wrote to `.claude/settings.local.json`.
- Both integrations install `journal`, `journal-read` and `journal-search`. Setup replaces the skills earlier versions installed and the original Claude writer. It reports edited local skills without overwriting them. Both agents leave commits to the user. Other agents can use the CLI directly.

**Privacy.** Journal text and metadata can become permanent Git history. Summarize decisions in your own words. Leave out credentials, secrets, private or customer information, raw transcripts and logs. Review the source before importing Markdown and use `read --dump PATH` to check entries before committing. The CLI stores submitted text without automatic redaction.

## Rules

- **Append-only.** The writer protects each table against `UPDATE`, `DELETE` and replacement inserts. Existing uncommitted parts gain replacement guards on their next append. Old committed parts stay byte-for-byte unchanged until `journal merge` replaces them. A correction is a new entry naming the old one's id. The triggers cannot prevent someone from replacing a file or changing the schema.
- **Part selection.** A machine writes under its own folder. An existing part must belong to the exact session and be absent from both `HEAD` and the Git index. Staging a part freezes it, including during a pending squash merge. The writer refuses ignored paths and stops if it cannot establish Git state.
- **What an entry is.** Headers on stdin, a blank line, then the Markdown body:

  ```
  agent: claude
  model: claude-opus-5-5
  session: <Claude Code session id>
  kind: fix
  title: Payments — webhook retries back off instead of failing
  topic: payment webhooks
  commit: d1e2f3a4

  What was asked, what changed and why, what was tried, what is open.
  ```

  `agent`, `kind`, `title` and the body are required; `topic` and `commit` repeat. Kinds: feature, fix, refactor, decision, issue, review, docs, thought, note. A commit must exist and is stored as its full SHA. The time, the local day, the branch and `HEAD` are recorded by `add`. Without `session`, `add` makes one and prints it.
- **Ids.** Any unique prefix finds an entry (`read --id 1a2b3c4d`). Ambiguous results show full 32-digit ids.
- **Machine names.** Lowercase letters, digits and dashes; `setup` takes the host name (macOS: `scutil --get LocalHostName`), `--machine` overrides it.
- **Other agents.** Codex, Antigravity and others write with `agent: codex`, `agent: agy`; `setup` prints the lines for a repository's `AGENTS.md`.

## Search

`read` and `search` first bring the cache level with the parts on disk:

- A machine folder whose modification time has not moved is skipped: adding, removing or writing a part moves it (SQLite's rollback journal is created and deleted beside the part). A folder that moved within the last 2 s is looked at again next time, as file system clocks tick coarsely.
- In a folder that moved, a part whose size or modification time changed is read again; reads run in parallel, and the writes go in one transaction. Parts that are gone, after a branch switch, lose their entries.
- A version mismatch or SQLite corruption triggers a rebuild from the parts. Other database errors propagate. Unreadable parts produce warnings and are retried. Imports stop if a part could not be read.
- Removing or reloading a part also removes its vocabulary counts. If the same entry occurs in two parts, the index shows one copy and retries the other so it remains visible across branch changes.

A query is the entries that match every word, together with `--topic` and `--commit`:

- **Words.** An FTS5 index (`unicode61`, diacritics folded) over title, topics and body. A word matches tokens that start with it (`webh` finds webhook) and several tokens in order (`retry-limits`). Chinese, Japanese and Korean characters are indexed one by one, so any run of them is found (`数据` in 数据库).
- **Commits.** A word of 4 or more hex digits also matches the commits entries name and the `HEAD` they were written at, by prefix.
- **Inside words.** A word also matches up to 200 words of the journal's own vocabulary that hold it past their start, the most used first, so `hook` finds webhook. They come from a trigram index of the vocabulary, so the index over the text stays a prefix index. On a journal of 464 entries, `ing` (200 such words) takes about 30 ms.
- **Typos.** A word found neither way is replaced by up to three vocabulary words whose normalized Damerau–Levenshtein similarity is 0.75 or more. Candidates come from the same trigram index. The output says so: `webhok → webhook`.
- **Topics.** `--topic` matches a topic equal to it, containing it, or with Jaro–Winkler similarity 0.85 or more; the topics used are printed.
- **Order.** bm25 over the words (title 5, topics 3, body 1); then entries naming a searched SHA; then the newest.

One release benchmark on an M-series Mac indexed 10,000 parts and 30,000 entries in 1.63 s. Warm searches took 10 to 31 ms, a day's read 7.6 ms, an add 36 ms and a search after an add 29 ms. The cache occupied 94 MB. Run `cargo test --release --test perf -- --ignored --nocapture` to measure on your machine.

## Import

`journal import-markdown DIR` reads `DIR/YYYY/MM/DD.md`. Each `## ` section becomes an entry of kind `note` from agent `markdown-import` in session `markdown-import`, with:

- the section's title; its topic is the title's text before ` — `;
- the body verbatim; headings inside code fences stay in the body, and trailing `---` lines go;
- the commits named in backticks (7 to 40 hex digits, ranges split) that git resolves;
- the time the heading line was committed (`git blame`), else the day's local midnight; sections keep their file's order.

An entry's id comes from its source path and section position. Files inside the repository use repository-relative paths, so distinct source directories can contain entries for the same date. External files use their canonical paths. Moving a source changes its identity. Earlier imports used only the day path and position, so a matching legacy id is recognized only when its title and body also match. Import only journals that were appended to. Inserting sections shifts later positions. A section whose text differs from the one already imported from its place stops the import, and nothing is written. Import a changed or rewritten journal from a folder with another name.

## Merge

`journal merge` copies every entry under `.journal/db/`, from all machines, into one new part in this machine's folder, `merged-<8 hex>.db`, then deletes the parts it copied. An `entry_machines` table keeps the machine each entry was written on.

- The new part is read back and compared before anything is deleted. A part that cannot be read, or two different entries under one id, stops the merge with nothing deleted. If a deletion fails, run it again: identical copies are merged into one.
- `add` and `import-markdown` wait while a merge runs (`.journal/cache/write.lock`). Stop agents that use an older binary first; it does not know the lock.
- Nothing is committed. Parts already committed stay in git history; parts never committed exist only in the merged part afterwards. Commit `.journal/db` to share the result.
- Later sessions write new parts beside the merged one. Each merge adds a full copy of the journal to git history, so merge rarely, and on one branch: two branches that both merge hold every entry twice until the next merge.
- Update the binaries in every clone first: older ones show merged entries under the merging machine's name.

## Source

One folder or file per system. A module uses only those above it in this table; held by review. No type carries behaviour: data are plain structs, and systems are free functions that take what they read and write.

| Module | System | Uses |
|---|---|---|
| `hex.rs` | hex ids and SHAs: the check, the short form, the prefix range | — |
| `text.rs` | how text is cut: index tokens, vocabulary words, trigrams | — |
| `sqlite.rs` | opening a database, waiting out locks, creating a schema once | — |
| `entry/` | what an entry is: fields, kinds, rules; `draft`, the text `add` reads; `time`, its formats | hex |
| `repo/` | the repository: `git` calls, the journal's `paths` | hex |
| `machine.rs` | this machine's name | repo |
| `store/` | the part files: `schema`, `part` (open, append, read), `select` (the part rule), `write` (a draft into its part, a merge into its own), `lock` (writers wait for a merge) | entry, hex, machine, repo, sqlite |
| `cache/` | the derived index: `open`, `scan` (the disk), `sync`, `lookup`, `query` (what search is made of) | entry, hex, repo, sqlite, store, text |
| `search/` | queries: `widen` (typos), `topics`, `snippet` | cache, entry, hex, text |
| `import/` | a Markdown journal into entries; `markdown` reads it | cache, entry, repo, store |
| `merge.rs` | every part into one, deleting the merged | cache, entry, repo, store |
| `setup/` | machine and clone configuration, optional agent hooks and skills | machine, repo |
| `tools/` | the three command lines, and `render` for their output | all above |

## Build

`./build.sh` on a Mac writes the nine binaries to `dist/`:

- macOS: `aarch64` and `x86_64` joined by `lipo` (universal).
- Linux: `x86_64-unknown-linux-musl`, static.
- Windows: `x86_64-pc-windows-gnu`, static; ARM Windows runs it through emulation.

Linux and Windows are cross-compiled with `cargo-zigbuild` run through `uvx`, both pinned in `build.sh` and fetched on first use; nothing is installed. `rust-toolchain.toml` pins Rust and its targets; SQLite is bundled, with FTS5, so every OS runs the same SQLite.

## Deploy

```bash
bash install.sh <repository> [--machine NAME] [--codex] [--claude]   # a release's install.sh
./deploy.sh <repository> [--machine NAME] [--codex] [--claude]       # this checkout, built
```

A release's `install.sh` downloads that release's archive and installs it only if its SHA-256 is the one `package.sh` wrote into the script. `deploy.sh` runs `build.sh`, then `install.sh --from dist`. Either way the binaries are copied, ignore and attribute rules added, Git is checked to track the binaries and parts, then `journal setup` runs with the selected options. Nothing is committed. In another clone, run `.journal/bin/<os>/journal setup` with the appropriate agent flags.

## Release

Set `version` in `Cargo.toml`, merge, then push the tag `v<version>`; only the owner can create `v*` tags. `.github/workflows/release.yml` builds on macOS, packs `dist/` into `release/` with `package.sh`, installs that archive in a new repository on each OS and writes, reads and searches an entry, then attests and publishes the archive and `install.sh`. Pull requests run every step but publishing. Releases are immutable: a fix ships as a new version.

## Limits

- Each install adds about 12 MB of binaries (three blobs) to the repository's history; install again only for a new version.
- Linux and Windows binaries are x86_64 only.
- Git treats parts as binary during merges (`-merge`). Keep machine names distinct and avoid running Git operations concurrently with a journal write.
- `read` and `search` see the working tree's parts: another branch's entries appear once merged.

## License

BSD 3-Clause; see [LICENSE](../LICENSE). The binaries also contain SQLite (public domain) and Rust crates under MIT, Apache-2.0 and similar permissive licenses.
