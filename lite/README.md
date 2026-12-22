# Plutos 1.0

A local Rust brain with bundled SQLite FTS5. Copy the executable into a trusted location outside the project. Run `plutos init` from a project directory. On Windows use the .exe. The optional installers in this directory place the distribution under ~/.local/share/plutos/rust-v1.0.0, check the archive against SHA256SUMS and run init. They leave global agent settings alone. Use the absolute executable path printed by init or add the directory to PATH.

## Bring your own agent

- Terminal agents use the commands below. File-only agents can read .plutos/brain/GUIDE.txt, the JSON records and existing handoff files.
- MCP clients can copy the mcpServers section printed by init. The default stdio command is `plutos mcp ROOT`. It is scoped to one trusted directory with eight read tools. Use `plutos mcp-write ROOT` only for agents trusted to store decisions and session summaries. Do not start overlapping servers with the same tool names.
- Codex can use the absolute executable path followed by `hook` for SessionStart and UserPromptSubmit. Review and trust both locally. Replace previous context hooks to avoid duplicates. The first event resets a cursor. The second recognizes task requests, selects a source tree, checks Git when available and returns a limited brief. Identical repeats are suppressed. Hook output is untrusted project data. Hooks never save raw prompts or conversations.
- For clients without native hooks, put the instructions in GUIDE.txt into their project instructions. A chat without local tool or file access cannot read a local project automatically.

## Commands

```sh
plutos init
plutos session-start
plutos recall "image validation"
plutos remember "Keep validation local"
plutos claim "The decoder reads metadata"
plutos supersede DECISION_ID "Updated decision"
plutos session-end "Reviewed decoder changes. Next check mobile input."
plutos history "validation"
plutos notes ./decisions.md "payment rule"
plutos notes ./notes "payment rule"
plutos check
plutos index ./src
plutos context ./src "Find the store imports"
plutos lookup ./src saveThing
plutos search ./src saveThing
plutos snippet ./src lib/store.js saveThing
plutos snippet ./src lib/store.js 20
plutos callers ./src lib/store.js lib/metrics.ts
plutos impact ./src lib/store.js
```

Memory commands use the current directory. For a different project use `recall --root ROOT QUERY`, likewise for history, remember, supersede, claim and session-end. Init, check and session-start accept a positional root. For graph commands use forward slashes relative to the selected directory.

Notes searches the sections of one Markdown file, or of every .md file under a folder, and returns each matching section with its file and line. It writes nothing and keeps no index. Headings tagged [OBSOLETE], [SUPERSEDED], [DEPRECATED], [RETIRED], [ESKİDİ] or [İPTAL] are hidden, as are hidden files and folders named archive. Limits are 5,000 files, 4 MB each and 64 MB total.

Recall, history and notes match word endings, Turkish letters typed in plain ASCII, and a small Turkish and English vocabulary of related words in src/words.txt. This is word matching, without a language model. Results that share only a minor part of the query are left out, so an empty answer is possible. Try different words then.

The MCP tools are plutos_recall (text), session_start, plutos_memory_check, plutos_context_for_task (task), plutos_search (query), plutos_snippet (file and symbol or a line number as a string), plutos_impact (paths), plutos_code_lookup (query or an array of paths with importersOnly set). Write mode adds plutos_remember and session_end (text).

## Data and safety

Back up project records before changing tools. Existing docs/handoff/CONTEXT.json and CONTINUITY.md remain intact. History includes archive/CONTEXT-*.jsonl and archive/SESSIONS-*.md. Normal queries exclude quarantined and superseded items. New records are individual files under .plutos/brain. Copy these with the handoff directory when moving projects. Keep private records out of public commits. Older clients may not read new records. No synchronization service, automatic transcript capture or remote model is required.

Check forces an index rebuild and reports missing sources and changed or unchecked fingerprints. Up to eight references per record are checked, within a 64 MB budget. Line ending changes can affect hashes. Treat memory and graph hits as candidates. Verify against current files. Source files are authoritative. Cache data can contain private text and names. Use a private directory with PLUTOS_LITE_CACHE or set it to off to disable persistence. Size and modification time are checked on refresh, so edits preserving both may require a rebuild. Memory limits are 20,000 inputs, 16 MB each and 64 MB total.

Code analysis is lexical. Direct and transitive links describe files, with best support for literal relative JS and TS imports. Dynamic imports and aliases can be missed. Snippets are heuristic, up to 42 numbered lines of 240 characters each. No project scripts are executed. Graph limits are 12,000 files, 50,000 entries, depth 40, 4 MB per source and 64 MB per refresh. Hidden files, links and common build directories are skipped.

## Build

From this directory with stable Rust and a C compiler, run `cargo test --locked` and `cargo build --release --locked`. The executable is in target/release. The legacy dashboard, coordination, vendor-specific integrations and optional embedding tools remain separate.
