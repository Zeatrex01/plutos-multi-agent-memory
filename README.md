# Plutos

Plutos gives your AI coding tools one shared memory. Claude Code, Codex, Cursor and others start every
session knowing what was decided, where the last one stopped and which files matter, instead of asking you
again. It is one small program that runs on your computer: no account, no server, no API key, no AI model.

**For** people who use AI coding tools on real projects, especially more than one tool on the same project.

```console
$ plutos remember "Merge concurrent edits per field, because last-writer-wins lost a note"
$ plutos session-end "Sync conflicts now merge per field. Next: test clock skew."

# next day, another AI tool
$ plutos recall "conflicting edits"
{"matches":[{"kind":"decision","text":"Merge concurrent edits per field, because last-writer-wins lost a note", …
```

## Install

**Let your agent do it.** Paste this into Claude Code, Codex, Cursor or any agent that can run commands:

> Set up Plutos in this project by following
> https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/plugins/plutos-setup/skills/plutos-setup/SKILL.md

**Claude Code plugin:** `/plugin marketplace add Zeatrex01/plutos-multi-agent-memory`, then
`/plugin install plutos-setup@plutos`, then say "set up Plutos here".

**By hand:**

```sh
# Linux and macOS
curl -fsSL https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.sh | sh
```

```powershell
# Windows, in PowerShell
irm https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.ps1 | iex
```

Then run `plutos init` in your project folder. The installer checks the download against its SHA-256 sum,
installs for your user only and changes no agent settings. Run the same command again to update: the program
stays at one path, so PATH, MCP settings and hooks keep working
([details](lite/README.md#install-and-update)). You can read it first:
[install.sh](lite/install.sh), [install.ps1](lite/install.ps1).

## What it does

- **Remembers decisions.** A decision is one small JSON file in your project. Replacing one takes the old
  version out of searches, so an agent does not act on it by mistake.
- **Keeps every agent current.** When a decision is replaced, each session that read the old one is told
  once, with the new text, whichever tool it runs in.
- **Stays small.** A close copy of an active record is not saved; the agent is told what already exists.
- **Hands work over.** The last session's summary is waiting for the next one, whichever tool opens it.
- **Finds the right note.** Search matches word endings and related words, and leaves out loosely related
  results. English is built in; another language is one text file, and Turkish is ready. It also searches
  your Markdown notes by section.
- **Knows the code.** It lists the files a task touches, who imports a file and what a change would affect.
- **Works with any agent.** Use the commands, the MCP server or a session hook.

## Good to know

- Search compares words, not meaning. Different words for the same thing can miss.
- Code links are best for JavaScript and TypeScript; other languages get file, symbol and text search.
- Records are plain text in `.plutos/brain/`. Do not store secrets there. Commit the folder to share the
  memory with your team, or ignore it to keep it private.
- Plutos searches saved decisions, notes and code, not past chats. To search earlier AI chat sessions too, you
  can use [deja-vu](https://github.com/vshulcz/deja-vu) alongside it.
- Nothing is sent anywhere: the program makes no network requests.

## More

- [Manual](lite/README.md): every command, MCP, hooks, limits, building from source
- [Brain recipe](RECIPE.md): build a personal Markdown brain shared by your AIs, with no program at all
- [PLUT_OS 0.6](docs/APP.md): the earlier Node.js app with a task board, approvals and a dashboard
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Releases](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases)

Apache License 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).
