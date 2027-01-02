# Plutos

Plutos gives AI coding tools a shared project memory. A connected agent can pick up the last handoff,
check earlier decisions and trace the effect of a code change. It runs locally in one executable
without an account or a model of its own.

## Connect a project with Plutos 1.3

After installation, run these commands in the project root.

```sh
plutos init
plutos doctor --brief
plutos install --agent codex
```

Review the proposed project files, then add `--apply` to connect read-only MCP and four local hooks.
Use `--agent claude` for Claude Code. Restart the client and review its permissions. A client may
require separate hook approval. For agents that use project files, try `plutos guide --agent gemini`
or `plutos guide --agent codex --skill`. Keep machine-specific settings out of Git.

- **See actual activity.** Ask for a normal project change, then compare `plutos doctor --brief` and
  `plutos activity`. Local counts distinguish connecting, calling and returning memory.
- **Carry decisions forward.** Pin up to three active decisions. Experimental preference suggestions
  and temporary handoffs are off by default. Review a suggestion before making it permanent.
- **Trace code.** Use `plutos lookup src chain:NAME` and `plutos lookup src impact:NAME` for candidate
  call paths. Verify the source before editing. Matching by name cannot resolve every call.

**Recommended query language.** Start with short English terms for code and technical documentation.
Turkish is supported. Use the original language for project decisions and local sources.
Keep exact names, identifiers and version numbers. Agents can answer in your language.
See [Context and Research](extensions/README.md) for examples.

See the [manual](lite/README.md) for existing hooks, local Markdown cards, limits and safe removal.

**For** people who use AI coding tools on real projects, especially more than one tool on the same project.

## Measured

| What | Result |
|---|---|
| Turkish automatic recall in 1.2.7 on ten development sets | **384 → 435 of 838** correct first hits. Hints on 561 unanswered questions fell from 51 to 0. [Measurements and limits](docs/EVIDENCE.md#turkish-automatic-recall-in-127) |
| Automatic recall in 1.2.6 on synthetic English and Turkish questions | **29 → 75 of 96** first hits on a known challenge, **100 → 104 of 384** on two new sets. False hints on the new controls fell from 29 to 27 of 256. [Results and limits](docs/EVIDENCE.md#automatic-recall-in-126) |
| An agent works from a decision while another agent changes the memory | Claude Code and Codex each answered right in **10 of 10** real sessions: the decision they read was replaced in 8, an unrelated one in 2 |
| Search in a memory of 19,000 records | **0.06 s**; the session hook adds 0.04 to 0.07 s to a message |
| Finding the note that holds the answer (LongMemEval-S, 500 questions) | In the first five results for **96.8%** |
| Size | About **4 MB** on Linux x64. Search runs offline. |

How each was measured, what it does not show, and the scripts to run it yourself: [docs/EVIDENCE.md](docs/EVIDENCE.md).
Ten cases per agent on one computer are a check that it works, not a statistic.

## What it looks like

```console
$ plutos remember "The API listens on port 8080"
```

Another agent, in another tool, asks which port to use and gets that decision. Later the first one changes it:

```console
$ plutos supersede r-1798…9675 "The API listens on port 9443, because the proxy took the earlier port"
```

The second agent is still in its session. Its next message arrives with this, once:

```text
Plutos: a decision this session read was replaced. Work from the new text and recheck what you based on the old one.
Old "r-1798…9675": The API listens on port 8080
Now "r-1798…2ad9": The API listens on port 9443, because the proxy took the earlier port
```

## Install

**Let your agent do it.** Paste this into Claude Code, Codex, Cursor or any agent that can run commands:

> Set up Plutos in this project by following
> https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/plugins/plutos-setup/skills/plutos-setup/SKILL.md

**Claude Code plugin:** `/plugin marketplace add Zeatrex01/plutos-multi-agent-memory`, then
`/plugin install plutos-setup@plutos`, then say "set up Plutos here".

**By hand:**

```sh
# Linux (1.3.2) and macOS (1.3.0)
curl -fsSL https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.sh | sh
```

```powershell
# Windows, in PowerShell
irm https://github.com/Zeatrex01/plutos-multi-agent-memory/releases/latest/download/install.ps1 | iex
```

Then run `plutos init` in your project folder. The installer checks the download against its SHA-256 sum,
installs for your user only and changes no agent settings. Run the same command again to update: the program
stays at one path, so PATH, MCP settings and hooks keep working
([details](lite/README.md#install-and-update)). For the Turkish vocabulary, set
`PLUTOS_LANG=tr` in the installer's environment, including on upgrades.
[Using Turkish hints](lite/README.md#turkish-automatic-hints) · [Connect any app using JSON or MCP](lite/README.md#call-from-an-application).
You can read the installers first:
[install.sh](lite/install.sh), [install.ps1](lite/install.ps1).

## A brain for you and all your AIs

Plutos remembers one code project. For everything else (who you are, how you decide, what you are working on)
this repository has a recipe for a shared brain: plain Markdown files in a folder of yours, such as Google Drive,
that Claude, ChatGPT, Gemini and others read before a job. No program needed. Paste this into an AI that can write
files there:

> Build my shared AI brain by following
> https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/plugins/plutos-brain/skills/plutos-brain/SKILL.md

What you get and why it is built this way: [RECIPE.md](RECIPE.md).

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
- **Shows what your agents carry for nothing.** `plutos usage` lists the skills and tool servers that Claude Code,
  Codex and Antigravity load at every start but never used, from the logs already on your computer.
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
- [What was measured](docs/EVIDENCE.md): the numbers above, their limits and the scripts behind them
- [PLUT_OS 0.6](https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/plut-os-0.6/docs/APP.md): the earlier Node.js app with a task board, approvals and a dashboard, kept on its own branch
- [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Releases](https://github.com/Zeatrex01/plutos-multi-agent-memory/releases)

Apache License 2.0 ([LICENSE](LICENSE), [NOTICE](NOTICE)).

## Optional extensions

[Context and Research](extensions/README.md) add scoped agent guidance and opt-in evidence retrieval. The core works independently.

**Plutos 1.3.2** can point agents to a specific line in a linked project document while retaining the current local decision. It also explains empty recall results. For agent guidance, install [Context 1.2.3](plugins/plutos-context/). See the [linked document guide](lite/README.md#use-a-personal-markdown-card) and [optional signed update setup](docs/plugin-updates.md).
