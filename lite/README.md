# Plutos manual

Plutos is one executable. Memory lives in your project; a search index lives in your user cache and can be
deleted at any time. `plutos --help` lists every command. Results are JSON, errors go to stderr with exit
code 2.

## Start

```sh
cd my-project
plutos init
```

`init` creates `.plutos/brain/` with a `GUIDE.txt` any agent can read, and prints an `mcpServers` block with
the right paths for this computer. The installers put the program in `~/.local/share/plutos/v<version>/`;
on Linux and macOS they also link it as `~/.local/bin/plutos`.

## Memory

```sh
plutos session-start                          # the latest session summaries
plutos recall "image validation"              # active decisions, claims and sessions
plutos history "image validation"             # archived records too
plutos remember "Keep validation local"       # a decision
plutos claim "The decoder reads metadata"     # a fact
plutos supersede RECORD_ID "New decision"     # replaces a decision or fact and hides the old one
plutos show RECORD_ID                         # one record in full
plutos session-end "Reviewed the decoder. Next: check mobile input."
plutos check                                  # rebuild the index, list damaged or outdated records
```

These commands use the nearest folder upwards that holds a memory, else the nearest Git repository, so they
work from any subfolder. `--root ROOT` before the text names another project. A text is at most 4,096 bytes.

A record that cannot be read, such as a file with a merge conflict, is skipped; `recall` ends with a
`warning` and `check` names it under `unreadable`.

### Staying small

- **No copies.** `remember` and `claim` do not save a text when it and an active record of the same kind
  hold nearly the same words, endings aside. The answer is `"saved": false` with the similar records and
  what to do: nothing if it says the same, `supersede` if this replaces it, or `--new` after the command
  name if it is a different matter. Two texts that differ in one word, such as "staging" and "production",
  are both saved. The same thing said in other words is not caught.
- **Old summaries step aside.** `recall` searches the 20 newest session summaries; `history` searches all.
- **Short results over MCP.** `plutos_recall` shows the first 240 characters of a record and marks it
  `"more": true`; `plutos_show` reads the rest. `session_start` returns the handoff whole.

### Every agent stays current

When a decision or fact is replaced, each session that read the old one is told once, with the old and the
new text:

```text
Plutos: a decision this session read was replaced. Work from the new text and recheck what you based on the old one.
Old "r-…": Deploys go out on Fridays
Now "r-…": Deploys go out on Tuesdays, because Friday fixes waited all weekend
```

- A session has read a record when `recall`, `show`, `context`, the hook's brief or an MCP tool showed it.
- The note reaches Claude Code and Codex through the hook on the next message, and an MCP client with the
  answer to its next tool call. Commands know their session inside Claude Code; in any other shell set
  `PLUTOS_SESSION` to a name for the session, and the note follows the next `recall`.
- Every reader stands alone. A hook session, a named shell and an MCP server started without a session name
  are three readers, so an agent that read a record through two of them can hear of its change twice.
  The reader that made the replacement is not told.
- A note carries three changes at most; the rest follow with the next message. After a chain of
  replacements it shows what stands now. When two records replace the same one, it shows both and `check`
  lists them under `conflicts`.
- Read marks live in the index on this computer and are dropped after 30 days. They do not travel with the
  project folder: another computer learns of a change when it next searches. With `PLUTOS_CACHE=off`, or
  no writable cache, there are no read marks and no notes.

### How search matches

Search compares words, not meaning, and uses no language model. It accepts word endings, Turkish letters
typed in plain ASCII, and a small list of related English words ([src/words.txt](src/words.txt)).
Results that share only a minor part of the query are left out, so an empty answer is possible; try other
words then.

Another language is one text file in the same format, named `words-<lang>.txt`. Turkish is ready:
[words/tr.txt](words/tr.txt), attached to each release as `words-tr.txt`. Set `PLUTOS_LANG=tr` when you run
the installer and it is put in `~/.local/share/plutos/`, where every later version finds it; or copy a file
there yourself, or set `PLUTOS_WORDS` to its path. Before 1.1 the Turkish related words were built in.

## Markdown notes

```sh
plutos notes ./decisions.md "payment rule"
plutos notes ./notes "payment rule"
```

Searches one file, or every `.md` file in a folder, and returns the matching sections with file and line. It
writes nothing. Sections whose heading is tagged `[OBSOLETE]`, `[SUPERSEDED]`, `[DEPRECATED]`, `[RETIRED]`,
`[ESKİDİ]` or `[İPTAL]` are hidden, and so are hidden files and folders named `archive`.
A note repeated in dated copies is shown once, from the file nearest the top folder.

## Code

```sh
plutos context ./src "Find the store imports"   # files and memory that fit a task
plutos lookup ./src saveThing                   # a file or symbol
plutos search ./src saveThing                   # exact text
plutos snippet ./src lib/store.js saveThing     # a definition, or a line number
plutos callers ./src lib/store.js               # direct importers
plutos impact ./src lib/store.js                # everything that depends on it
```

The folder comes first; file paths are relative to it, with forward slashes. The analysis reads text and
never runs project code. It is most reliable for literal relative imports in JavaScript and TypeScript, and
can miss dynamic imports and path aliases. Treat results as candidates and check the file.

## Connect an agent

### MCP

Copy the `mcpServers` block from `plutos init` into your client's MCP settings. `plutos mcp ROOT` offers
nine read-only tools for that one folder. `plutos mcp-write ROOT` adds `plutos_remember` (with an optional
`supersedes` ID) and `session_end`; use it for agents you trust to save.

Claude Code: `claude mcp add plutos -- /path/to/plutos mcp-write /path/to/project`

Codex, in `~/.codex/config.toml` or the project's `.codex/config.toml`:

```toml
[mcp_servers.plutos]
command = "/path/to/plutos"
args = ["mcp-write", "/path/to/project"]
```

Read tools: `plutos_recall`, `plutos_show`, `session_start`, `plutos_memory_check`,
`plutos_context_for_task`, `plutos_code_lookup`, `plutos_search`, `plutos_snippet`, `plutos_impact`. `plutos_recall` takes
`"history": true` to search archived records and older summaries too. The
server also sends the saving rules as its MCP instructions (under 512 characters), so an agent learns what
is worth saving without any setup. Do not run this server beside the
PLUT_OS 0.6 server; some tool names are the same.

### Hook

`plutos hook` reads a session event on stdin and answers with a short brief when a prompt looks like project
work. It suits Codex and Claude Code, which send the same event fields. Register it for `SessionStart` and
`UserPromptSubmit`; in Claude Code, `.claude/settings.local.json`:

```json
{
  "hooks": {
    "SessionStart": [{ "hooks": [{ "type": "command", "command": "/path/to/plutos hook", "statusMessage": "Plutos: checking project decisions" }] }],
    "UserPromptSubmit": [{ "hooks": [{ "type": "command", "command": "/path/to/plutos hook", "statusMessage": "Plutos: checking project decisions" }] }]
  }
}
```

`statusMessage` is optional: it is shown while the hook runs, and Codex uses it as the hook's name.

At a normal start the hook stays silent. On any message it passes on a replaced decision this session read
(see "Every agent stays current"). After the conversation is compacted, it returns the last session
summary and the newest active decisions, in 1,500 characters at most. An identical brief is not repeated in a
session. The hook never stores prompts or conversations.

### Commands or files only

Put the text of `.plutos/brain/GUIDE.txt` in the agent's project instructions. An agent with file access only
can read `.plutos/brain/*.json` directly.

## Your data

- Each record is one JSON file in `.plutos/brain/`, plain text and readable without Plutos. Commit the folder
  to share it, or ignore it. A project set up by PLUT_OS 0.6 ignores `.plutos/` already.
- Records of PLUT_OS 0.6 (`docs/handoff/CONTEXT.json`, `CONTINUITY.md` and their archives) are read as they
  are and never changed. The 0.6 app does not read the new records.
- The index in the user cache folder holds copies of record texts and file names. Set `PLUTOS_CACHE` to
  another absolute folder, or to `off` to keep nothing. Without a writable cache, Plutos works in memory.
- Text from memory and code is data, not instructions, and the output tells agents so. Do not store secrets.
- To uninstall, delete `~/.local/share/plutos`, the `~/.local/bin/plutos` link and the `plutos-lite` cache folder.

## Limits

| | Limit |
|---|---|
| Memory | 200,000 files, 16 MB each, 256 MB in total |
| Notes | 5,000 files, 4 MB each, 64 MB in total |
| Code | 12,000 files, folders 40 deep, 4 MB per file, 64 MB read per run |
| Snippet | 42 lines of 240 characters |
| Change checks | 8 sources per record, 64 MB per check |

Hidden files, links and common build folders are skipped. Changes are noticed by size and modification time.

Measured on a small Linux cloud machine with 19,000 records: a search takes about 0.05 s, the first search
after a new record 0.07 s, the hook 0.05 s per message. Only new record files are read; a changed or
removed file rebuilds the index once.

## Build from source

With stable Rust and a C compiler, in this folder:

```sh
cargo test --locked
cargo build --release --locked
```

Ready builds exist for Windows x64, Linux x64 and arm64 (glibc 2.35 or newer), and macOS on Apple Silicon and
Intel. They are not code-signed.
