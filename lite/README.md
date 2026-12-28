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
the right paths for this computer.

## Install and update

The installers put the program at one path that never changes: `~/.local/share/plutos/bin/plutos`
(`plutos.exe` on Windows). On Linux and macOS they also link it as `~/.local/bin/plutos`. On Windows, set
`$env:PLUTOS_PATH = '1'` before you run the installer and it adds that folder to your user PATH; without it
PATH is left alone.

**To update, run the installer again.** It replaces the program in place, so PATH, MCP settings and hooks keep
working, and only the current version stays on disk. A session that is running Plutos keeps the old program
until it ends. To go back, name the release: `PLUTOS_VERSION=1.0.1` (`$env:PLUTOS_VERSION = '1.0.1'`) before
the same command.

**Coming from 1.0.x.** Those releases lived in a folder per version (`~/.local/share/plutos/v1.0.1/`), so
settings that named that folder broke at every update. The installer looks for the old folder's name in PATH,
in this user's agent settings (`~/.claude.json`, `~/.claude/settings*.json`, `~/.codex/config.toml`,
`~/.codex/hooks.json`, `~/.cursor/mcp.json`, `~/.gemini/settings.json`) and in the same files of the folder
you run it in. It only reads them. If one still names the old folder, the folder is kept and the file is
listed: put the new path there and run the installer again. If none does, the old folder is removed and the
installer says so. It cannot see the settings of your other projects: if one of them reports that the
program is missing, put the new path there.

**Hook approval in Codex.** Codex asks you to approve a hook once and records that approval against the
hook's definition, which holds the command line ([Codex hooks](https://developers.openai.com/codex/hooks)).
Moving a hook from a 1.0.x folder to the new path changes that line, so Codex asks once more: open `/hooks`
(in the app, Settings, Hooks) and approve it. Later updates leave the line as it is. The Codex documentation
says approval follows the definition; an update under a running Codex has not been tested by us yet.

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
- An agent's suggestion does not replace the owner's decision. A record file that says `"source": "agent"`
  (or `"measurement"`), in the record or one level down, and names a decision under `supersedes` is shown
  with kind `proposal` next to that decision, which stays. Once the owner approves, `supersede` the proposal:
  the new record replaces both. A decision counts as the owner's unless it says `"source": "agent"`. Records
  saved with `remember`, `supersede` or `plutos_remember` carry no such field and count as approved, so
  save only what the owner decided.
- Read marks stay on this machine. Plutos prunes marks older than 30 days at session start or on
  `check`. The hook batches up to 64 marks per project in a small `.reads` file beside the SQLite index.
  It stores session hashes, record IDs and times. A full batch moves into the index. The hook checks
  pending marks when a decision changes. Use the same version across clients because older clients
  only check SQLite. Project records always go straight to their usual files.
- With `PLUTOS_CACHE=off` or no writable cache, Plutos keeps no read marks and sends no change notices.

### How search matches

Search runs locally without a language model. It accepts word endings, Turkish letters
typed in plain ASCII, and related English words from [src/words.txt](src/words.txt).
Memory searches match digit-bearing tokens in full, so `AB125` does not expand to `AB1251`.
In vocabulary files, `filler` marks question words and units that cannot establish a topic by themselves.
Use `specific` for a qualifier that must appear in an automatic hint. For example, add
`specific retail wholesale` to your word file to keep the two channels apart. List each spelling
you use in lowercase without accents. Include singular and plural forms if both occur.
Use `alias` for expressions with the same meaning in automatic hints. For example,
`alias contact help_desk helpdesk` matches a project contact under either spelling.
An underscore joins two adjacent words. A trailing `*` allows a letter ending on a
stem of at least three letters. Keep identifiers and distinct product variants separate.
These aliases leave direct searches, duplicate detection and stored records unchanged.
A question that specifies a unit can reject records in the wrong dimension. Plutos
retrieves the original wording and does not convert the value.
When the first pass has no automatic hint, the hook can look for a matching subject and
property in the visible excerpt. For example, “How heavy is the amber crate?” can find
“The amber crate weighs 32 grams.” A price alone cannot supply a weight. The second pass
considers up to 64 active decisions and claims. With more candidates it tries a narrower
query once, then stays silent if there are still too many. Equal top scores also produce
no second-pass hint.

The optional `relate` rows in a language file connect expressions and unit names for this
check. For example, `relate mass kilograms kilogram kg` identifies a mass. Keep distinctive
names as ordinary words. The check also filters incompatible first-pass hints. A question
with no shared subject or with indirect wording may still miss. Check the suggested
record in context and try a specific word from the project with `plutos recall` if needed.

Another language is one text file in the same format, named `words-<lang>.txt`. Turkish is ready:
[words/tr.txt](words/tr.txt), attached to each release as `words-tr.txt`. Set `PLUTOS_LANG=tr` when you run
the installer and it is put in `~/.local/share/plutos/`, where an update leaves it; or copy a file
there yourself, or set `PLUTOS_WORDS` to its path. Before 1.1 the Turkish related words were built in.

### Turkish automatic hints

Use the `words-tr.txt` from the same release as the executable. For example, a project
can have both “Gamze, Sercan’ı çalışma salonunda saat 15:40’ta aradı.” and “Sercan,
Gamze’yi çalışma salonunda saat 11:25’te aradı.” The question “Sercan’ı çalışma salonunda
Gamze saat kaçta aradı?” points to the first call. If only the first call is on file,
a question about Sercan calling Gamze can leave the hook silent. When the hook returns
a record, you can check the participants and time in the original wording.

The `tr` rules in the Turkish file supply forms for roles, actions, endings and units.
The hook uses them alongside the ordinary vocabulary. It checks the requested value
against the visible excerpt and can reject an answer about the reverse action or a
different unit. Keep the subject, decision and value together in the note. General
questions, indirect wording and long passages can still miss or bring up an unrelated
result. Try `plutos recall` with a distinctive term if the hint is missing.

An update without `PLUTOS_LANG` leaves your installed language file in place. To get
the new forms on upgrade, save any local edits first and run the installer with
`PLUTOS_LANG=tr`. If you set `PLUTOS_WORDS`, update the file at that path as well.
Manual searches and Markdown notes use the existing search rules.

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
plutos lookup ./src "delete old sessions"       # code that fits a description
plutos search ./src saveThing                   # exact text
plutos snippet ./src lib/store.js saveThing     # a definition, or a line number
plutos callers ./src lib/store.js               # direct importers
plutos impact ./src lib/store.js                # everything that depends on it
```

The folder comes first; file paths are relative to it, with forward slashes. The analysis reads text and
never runs project code. It is most reliable for literal relative imports in JavaScript and TypeScript, and
can miss dynamic imports and path aliases. Treat results as candidates and check the file.

A description is compared with names, comments and bodies of the code. Each file it finds has `at`, the places
that fit best as `name:line`. It compares words and a list of related words, not meaning, so words that the code
or its comments use work best. With the Turkish word file, Turkish descriptions find English code.

`snippet` shows a definition only. When a file uses a name but does not define it, the answer says so and names
the lines; when it defines the name more than once, `also` lists the other lines.

## What your agents carry

```sh
plutos usage                    # the last 30 days
plutos usage --days 7
plutos usage --shared FOLDER    # together with your other computers and cloud sessions
```

Every skill and every connected tool server adds text to the start of each session, used or not. `usage` reads
the logs that Claude Code, Codex and Antigravity already keep on this computer and answers at once: how large a session's
first request is, which servers and skills it was offered, and which of them no session used. A plugin is
named when none of its skills was used. It turns nothing off.

- A log is read once. The next run reads only logs that are new or have changed.
- It keeps names, counts and dates in your user cache, never text, paths or project names. `--shared` writes
  the same into the folder you name and adds what other computers left there, so choose a folder only you
  can read. A cloud session sees only its own log; run it there with the same folder to include it.
- The size of the first request is what the agent recorded. Sizes of single items are estimates.
- "Never used" means: not in these logs. A plugin can also bring tools and agents that this does not
  count, and a job that runs elsewhere leaves no trace here.
- Only what was still offered in the last seven days is listed as never used. A connector that appears under two
  names is counted once, and so is a call that a continued or copied session repeats.
- A skill counts as used when it is called, when its `SKILL.md` is read or, in Codex, when a program runs from its
  folder. Copying or searching the file does not count.
- `neverUsedTokensPerSession` is what a typical session of the last seven days carried of it. The lists hold everything
  that was offered in any session, so their sum is larger.
- A plugin marked `"hooks":true` runs something in the background although nobody calls it.
- Logs that Codex has compressed (`.zst`) are read too; `unreadable` counts the damaged ones.
- Antigravity does not record which skills it offered, so its use is compared with `~/.gemini/config/skills`. Of its
  tool servers only the used ones are listed.

## Connect an agent

### Call from an application

Use the CLI for one request or reuse a single MCP process for many requests. `init` prints a
read-only server entry with absolute paths. Pass the argument array directly, including spaces
or non-ASCII characters in folder names. No shell interpolation is needed.

```python
import json
import subprocess
from pathlib import Path

root = str(Path.cwd().resolve())

def plutos(*args):
    result = subprocess.run(["plutos", *args], check=True, capture_output=True,
                            encoding="utf-8", timeout=30)
    return json.loads(result.stdout)

# Once at setup. Merge this entry into the client's existing server list.
server = plutos("init", root)["mcpServers"]["plutos"]
# At query time. An empty list means no match. Check warning records separately.
rows = plutos("recall", "--root", root, "upload limit")["matches"]
```

For a large external knowledge base, a generator can provide one snapshot at
`docs/handoff/CONTEXT.json` in a fresh project. Use stable, unique IDs. A minimal example is

```json
{"claims":[{"id":"storage-limit","claim":"The upload limit is 27 MB."}]}
```

Write a complete snapshot atomically. Never overwrite somebody else's registry or put secrets in
the file. Run `plutos init` once after provisioning to populate the local index. Normal agent writes
still go to individual project files. No conversion of existing memory is required.

### MCP

Copy the `mcpServers` block from `plutos init` into your client's MCP settings. `plutos mcp ROOT` offers
nine read-only tools for that one folder. `plutos mcp-write ROOT` adds `plutos_remember` (with an optional
`supersedes` ID) and `session_end`; use it for agents you trust to save.

Claude Code: `claude mcp add plutos -- /path/to/plutos mcp /path/to/project`

Codex, in `~/.codex/config.toml` or the project's `.codex/config.toml`:

```toml
[mcp_servers.plutos]
command = "/path/to/plutos"
args = ["mcp", "/path/to/project"]
```

Read tools: `plutos_recall`, `plutos_show`, `session_start`, `plutos_memory_check`,
`plutos_context_for_task`, `plutos_code_lookup`, `plutos_search`, `plutos_snippet`, `plutos_impact`. `plutos_recall` takes
`"history": true` to search archived records and older summaries too. The
server sends instructions for the active access mode. The tool list includes MCP
[annotations](https://modelcontextprotocol.io/specification/2025-11-25/schema#toolannotations)
for local reads. Reads can maintain the index and reader marks. The explicit cache rebuild and
both write operations are marked as mutations. Clients decide when approval is required.
Do not run this server beside the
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

In Codex the same `hooks` object goes in `~/.codex/hooks.json`, or in `.codex/hooks.json` of a project you
trust. Codex skips a new hook until you approve it: open `/hooks` (in the app, Settings, Hooks).

Short English and Turkish questions can retrieve decisions even without a coding command.
The hook checks the visible excerpt for at least two matching topic words and keeps up to two
of the strongest hints. A question alone does not trigger code indexing. A prompt that also
matches a project task can still include code context. For a very short query, use `plutos recall`
directly. Automatic retrieval is lexical and may miss synonyms or a detail deep inside a record.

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
| Snippet | 42 lines of 240 characters; a longer line ends with `[cut: N more characters]`, and `next` is the line to go on from |
| Change checks | 8 sources per record, 64 MB per check |

Hidden files, links and common build folders are skipped. Changes are noticed by size and modification time.

Measured on a small Linux cloud machine with 19,000 records: a search takes about 0.06 s, the first search
after a new record 0.06 s, the hook 0.04 to 0.07 s per message. Only new record files are read; a changed or
removed file rebuilds the index once (0.5 s). How this was measured: [docs/EVIDENCE.md](../docs/EVIDENCE.md).

## Build from source

With stable Rust and a C compiler, in this folder:

```sh
cargo test --locked
cargo build --release --locked
```

Ready builds exist for Windows x64, Linux x64 and arm64 (glibc 2.35 or newer), and macOS on Apple Silicon and
Intel. They are not code-signed.
