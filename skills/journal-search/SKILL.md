---
name: journal-search
description: Search the repository's journal (.journal/) by keywords, with typos widened to close words, by topic or by commit SHA
allowed-tools: Bash(.journal/bin/macos/search:*), Bash(.journal/bin/linux/search:*), Bash(.journal/bin/windows/search.exe:*), Bash(.journal/bin/macos/read:*), Bash(.journal/bin/linux/read:*), Bash(.journal/bin/windows/read.exe:*)
---

# Search the journal

Run from the repository root, with the binary for this OS:

| OS | Search |
|---|---|
| macOS | `.journal/bin/macos/search` |
| Linux | `.journal/bin/linux/search` |
| Windows | `.journal/bin/windows/search.exe` |

- `search tornado warmup` — entries holding every word; a word matches as a prefix (`torn` finds tornado), Chinese by characters (`扔扔`). A word found nowhere is widened to close words, and the first line says so (`tornadoe → tornado`).
- `search e94fd2de` — 4 or more hex digits also match commits the entries name and the HEAD they were written at.
- `--topic "arena audio"` — entries with that topic, one containing it or one close to it; `--commit <sha>` — by commit only.
- `--limit 50` — more than the default 20; `search --topics` — the topics in use, most used first.

Each hit is one line (time, machine, kind, id, title) and an excerpt; `read --id <id>` shows the whole entry.
