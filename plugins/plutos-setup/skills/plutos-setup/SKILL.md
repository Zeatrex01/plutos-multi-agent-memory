---
name: plutos-setup
description: Install Plutos (one shared local memory for AI coding tools) and connect it to the current project. Use when the person asks to install, set up, update or connect Plutos.
---

# Set up Plutos

Plutos is one local program with no network use. You install it for this user, create the project's memory and
connect the AI tools the person uses. Speak the person's language.

# Steps

1. **Check.** Run `plutos --version`, or `~/.local/share/plutos/bin/plutos --version`. If the version is the
   [latest release](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest), skip to step 3.
   A folder named `~/.local/share/plutos/v1.0.x/` means an older install: go on with step 2.
2. **Install.** Tell the person you will download it from GitHub, then run:
   - Linux, macOS: `curl -fsSL https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.sh | sh`
   - Windows PowerShell: `irm https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.ps1 | iex`

   It verifies the SHA-256 sum and prints the program's full path, which stays the same after every update.
   Use that path below if `plutos` is not found. On Windows, ask whether to add it to PATH; if yes, set
   `$env:PLUTOS_PATH = '1'` for that command.
   **Updating** is the same command. If it says it kept an old version folder, it lists the settings files
   that still name that folder: show the person each change, put the new path there, and run it again. A
   Codex hook whose path changed must be approved once more by the person in Codex (`/hooks`).
   If the person's notes or decisions are in Turkish, set `PLUTOS_LANG=tr` for that command (`$env:PLUTOS_LANG = 'tr'`
   in PowerShell): it adds the Turkish related words to search.
3. **Create the memory.** In the project folder, run `plutos init`. Existing PLUT_OS records in `docs/handoff/`
   are read as they are.
4. **Connect.** Confirm which clients the person wants. Inspect `plutos doctor --brief` and preview
   `plutos install --agent codex` or `plutos install --agent claude`. Explain the project paths, four
   hooks, read-only MCP and local counts. With authorization apply the reviewed plan with `--apply`.
   Keep generated settings out of Git and preserve the cache for rollback. For a previously registered
   bare hook, verify its path and cache and offer `plutos existing-hooks on` instead of a duplicate.
   For project instructions use `plutos guide --agent CLIENT` with codex, claude or gemini.
5. **Verify.** Ask the person to restart the client and inspect /hooks and /mcp. Never approve hooks
   for them. Check `plutos doctor --brief` after a task. Explain whether a hook ran, a tool was called
   and a decision was returned. Keep experimental capture and temporary handoffs off unless requested.

# Rules

- Never store secrets, raw chats or guesses. Save a decision only when the person made or approved it.
- Never delete existing notes or records. To replace a decision, use `plutos supersede ID "…"`.
- If the download or checksum fails, stop and say so. Do not install from anywhere else.

Every command is in the [manual](https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/lite/README.md).
