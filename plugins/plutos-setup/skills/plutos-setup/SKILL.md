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
4. **Ask once:** which AI tools should use it, whether they may save decisions themselves, and whether the
   memory in `.plutos/brain/` should be committed to Git or kept private.
5. **Connect each tool** with the full paths from step 3 (`mcp-write` if it may save, else `mcp`):
   - Claude Code: `claude mcp add plutos -- <program> mcp-write <project>`
   - Codex: a `[mcp_servers.plutos]` table with `command` and `args` in `.codex/config.toml`
   - Others: the `mcpServers` block that `init` printed, in that tool's MCP settings
   - No MCP: add the text of `.plutos/brain/GUIDE.txt` to the tool's project instructions

   Show each settings change before you write it, and keep what is already there.
6. **Offer the session hook** to Claude Code and Codex. With it the agent is told on its next message when a
   decision it read was replaced, and gets the last handoff back after a compaction, without asking. If the
   person agrees, register `<program> hook` for `SessionStart` and `UserPromptSubmit`, with the JSON in the
   manual's "Hook" section: Claude Code in `.claude/settings.local.json`, Codex in `~/.codex/hooks.json`.
   Codex skips a new hook until its user approves it: ask the person to open `/hooks` in Codex (in the app,
   Settings, Hooks) and approve it. Never approve it for them.
7. **Verify.** Run `plutos check`. Offer to save one real decision the person already made with
   `plutos remember "…"`, then find it with `plutos recall`. Ask them to restart the connected tools.

# Rules

- Never store secrets, raw chats or guesses. Save a decision only when the person made or approved it.
- Never delete existing notes or records. To replace a decision, use `plutos supersede ID "…"`.
- If the download or checksum fails, stop and say so. Do not install from anywhere else.

Every command is in the [manual](https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/lite/README.md).
