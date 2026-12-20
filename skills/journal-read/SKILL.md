---
name: journal-read
description: Read the repository's journal (.journal/) — a day's entries, a session's, or one entry by id
allowed-tools: Bash(.journal/bin/macos/read:*), Bash(.journal/bin/linux/read:*), Bash(.journal/bin/windows/read.exe:*)
---

# Read the journal

Run from the repository root, with the binary for this OS:

| OS | Read |
|---|---|
| macOS | `.journal/bin/macos/read` |
| Linux | `.journal/bin/linux/read` |
| Windows | `.journal/bin/windows/read.exe` |

- `read` — today's entries; `read 2026-12-18` — that day's.
- `read --titles` — one line an entry: time, machine, kind, id, title.
- `read --session <session id>` — everything a session wrote.
- `read --id 1a2b3c4d` — one entry; an id prefix that fits several lists them.

Entries come from every machine and session in the working tree, oldest first; each shows time · machine · agent/model · kind · branch@HEAD · id, then its topics and commits.
