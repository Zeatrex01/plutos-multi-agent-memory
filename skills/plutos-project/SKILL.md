---
name: plutos-project
description: Set up the current folder as a Plutos project (shared board, session record, checked facts for several AIs) when the plutos plugin is installed. Use when the person asks to add Plutos, the project record or the shared board to this project.
---

# Plutos project

1. Confirm the folder: the project root the person means (default: the folder Claude Code opened, or its
   git root). Say what will be written: `docs/handoff/` (board, roster),
   `AGENTS.md` / `CLAUDE.md` / `GEMINI.md` and `.cursor/rules/` entry files where missing (existing files
   stay untouched), `.plutos/` settings and a launcher, and new lines in `.gitignore`.
2. Run, with the project folder as the path:
   `node "${CLAUDE_PLUGIN_ROOT}/cli.mjs" init "<project folder>"`
   If `${CLAUDE_PLUGIN_ROOT}` was not filled in, call the `plutos_project_info` tool: its `fix` names the
   exact command.
3. Tell the person to start a new session in that folder: the brief and the project tools load then.
4. If the command fails, report its output as it is; do not hand-write the project files.
