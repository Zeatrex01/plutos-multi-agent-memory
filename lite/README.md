# Plutos manual

Plutos runs locally as one executable. Project records live in `.plutos/brain/`. The private user cache holds a rebuildable index and, if you connect an agent, the metadata needed to undo those settings. **Keep that cache until you disconnect.** Most commands return JSON. `--help` and `doctor --brief` are plain text. CLI errors go to stderr with exit code 2. A hook can stay silent so host work can continue.

## Start

Use Plutos 1.3 or later for the project connection commands below. Run them from the project root after [installing the program](#install-and-update).

```sh
cd my-project
plutos init
plutos doctor --brief
plutos install --auto
```

`init` creates `.plutos/brain/`, a readable `GUIDE.txt` and the local index. It prints a read-only MCP configuration. It does not start an agent. The first three steps to live use are a connection the owner accepts, the client loading that connection, and a normal task for which Plutos returns evidence.

### Scope a delegated task

Use `plutos session-start --root ROOT` at the verified project root. Pass the returned local projectId to the next agent. Its first lookup should use `plutos --project-id ID session-start --root ROOT`. Keep the same prefix for recall and code context. Stop if the ID does not match. MCP clients can provide the ID in tool arguments. See the [Context guide](../plugins/plutos-context/README.md) and [test boundaries](../docs/scoped-context-checks.md). Older installations without ID support require independent root verification.

From 1.3.1, the same guard covers `plutos --project-id ID brain status --root ROOT` and `plutos --project-id ID brain search --root ROOT TOPIC`. Only linked cards are searched. An explicit task index line such as `Task: layout, banner — guide.md:9 Keep the badge visible.` may provide a fallback hint when two distinct tags match and no stronger answer qualified. Treat it as a lead and verify the original source.

On supported connected hosts, subagent startup includes active local decisions, with pins first. Parent session summaries stay out of that event. A client without hooks can use the Context skill or project guide. None of these controls intercepts direct filesystem access. A host that skips every integration cannot be forced to call the CLI.

### Connect the project

Use the project root for setup and removal. From elsewhere add `--root PATH` to each command. `doctor`, memory commands and local status checks without a root find the closest project. Configuration changes use the directory you selected. An installed hook refuses an event from a sibling project or nested checkout.

| Client | Preview | Local files when applied |
| --- | --- | --- |
| Codex | `plutos install --agent codex` | `.codex/hooks.json`, `.codex/config.toml` |
| Claude Code | `plutos install --agent claude` | `.claude/settings.local.json`, `.mcp.json` |
| Both detected clients | `plutos install --auto` | Only selected profiles, all checked before a write |

Read `project`, `changed`, `blocked`, each client's `issues` and the proposed `target`. Append `--apply` only after reviewing the paths, commands and permissions. Installation uses read-only MCP, four host events and local activity counts unless counting has been explicitly disabled. It leaves global profiles and existing trust choices alone. Keep machine-specific files out of source control.

Restart the local client and review `/hooks` and `/mcp`. Approve only commands and paths you recognize. New Codex hooks wait for review. Other clients or managed environments may disable events or tools. A local install cannot make a cloud agent run commands on your computer.

**Existing bare hooks.** If user settings already run `plutos hook`, check the path and effective cache. To reuse that registration after its executable has been updated to this preview, run `plutos init`, `plutos existing-hooks on` and optionally `plutos activity on` at the project root. This changes only local project behavior. A registration with two events still has two events. Bare invocations appear under `other`. `plutos existing-hooks off` restores legacy behavior while leaving registered commands, pins and independent opt-ins intact.

**Instructions or a project skill.** For an agent that reads repository files, preview `plutos guide --agent codex`, `--agent claude` or `--agent gemini`. This proposes a small block in `AGENTS.md`, `CLAUDE.md` or `GEMINI.md`. Use `--skill` instead for a portable `skills/plutos-recall/SKILL.md` in `.agents`, `.claude` or `.gemini`. Add `--apply` to the selected command to write it. The host chooses what it loads or invokes. A shadowing instruction file or client document limit can prevent discovery. Check `doctor` for details. Gemini integration here uses project files. The client still needs access to a trusted CLI or MCP server.

Updating the CLI leaves existing project skills in place. For an unchanged 1.3.1
skill, preview removal with `plutos guide --agent codex --skill --remove`.
Review the target before appending `--apply`. Preview and apply creation again
with `--skill` to install the new guidance. Keep custom copies for manual review.


### What triggers memory

| Event or action | What the agent can receive |
| --- | --- |
| Connected `SessionStart` | Tool guidance, pinned and recent active decisions, the last local summary, a current checkpoint and the number of pending reviews. The brief is capped at 1,500 characters. |
| `SessionStart` after compaction | A bounded reminder of the current state. An empty project can stay silent. |
| Connected `SubagentStart` | A short tool guide and pinned decisions, capped at 1,100 characters. The child gets no parent conversation. |
| `UserPromptSubmit` | A question can retrieve relevant records. A change request can add standing constraints and code candidates. A request to resume can restore a summary or checkpoint. Unchanged repeated briefs and unrelated chat usually stay quiet. A changed decision the session read can surface on the next message. |
| `Stop` | Optional local checkpoint at a turn boundary. It returns no follow-up request and cannot declare work complete. |
| CLI or MCP call | The client explicitly asks for the handoff, a topic or code evidence. The server's initialization instructions describe when to call each tool. |

No background service watches your conversations. Host events depend on the client. A fresh project has no decisions until a person or an authorized writer saves them. There is no automatic training step.

### Inspect actual use

```sh
plutos doctor --brief
plutos activity
plutos explain "Could you refresh the home page?"
```

`doctor` distinguishes `countingOff`, `unverified`, `initializedOnly`, `called` and `memoryReturned`. A successful MCP handshake alone says nothing about tool use. Check `lastHookUtc`, `lastMcpCallUtc` and `lastMemoryReturnUtc` after an ordinary task. The report separates CLI and unidentified hooks. Removing a connection can leave historical activity. A fresh installation marks earlier observations as previous. Compare times with your current session.

`activity on`, `off` and `reset` control local counts and UTC times. Reset clears observed counts while keeping the switch. The counters contain no prompts, replies, paths or record IDs. Other stores, such as the index and optional review queue, have different contents. Counts are best-effort on busy or unavailable storage. Another process can invoke the same public command. Check the agent's output for actual compliance.

`explain` simulates a fresh connected prompt. Its outcome distinguishes a returned memory, a checkpoint, code context only, a lookup without a hit and an unrecognized request. It neither proposes a decision nor consumes a change notice, writes a session receipt or increments usage. It can refresh the normal search caches.

### Review, pin and resume

Preference capture is experimental and disabled by default. Review is a workflow for trusted local users. Anyone with shell write access can run the approval command. Never give write access to an agent that should only read.

- `plutos capture on` enables review of short English and Turkish preferences in prompt events. `plutos capture list` shows pending text. New sessions get only a count. Use `plutos capture approve ID` after owner review or `plutos capture dismiss ID`. To replace a prior decision, check it first and use `plutos capture approve ID --supersedes RECORD_ID`. A possible match can block ordinary approval. Similarity is heuristic and can miss conflicting wording. Approvals and dismissals suppress immediate repeats.
- When capture is already enabled, a local agent with permission to use the CLI can propose a missed rule with `plutos capture propose "one short non-sensitive rule"`. This is useful when a longer task combines a temporary instruction and a permanent preference. The candidate is marked `origin: agent` in the owner's list. Verify that the proposed wording matches what the owner meant. This command cannot enable capture or activate a decision. The read-only MCP server has no approval tool.
- The queue keeps up to 24 candidates in an external local file. The oldest pending item can be displaced. Seven-day-old candidates expire from use. File cleanup happens on an update. `plutos capture off` removes the queue and its repeat-suppression data. Detection deliberately skips many one-off tasks, questions, paths and sensitive-looking messages. Filters can make mistakes. Keep this option off for sensitive sessions.
- `plutos pin RECORD_ID` highlights up to three active project decisions. `plutos pin` lists them. `plutos unpin RECORD_ID` removes a pin. A pin follows a unique replacement. Missing or competing successors are reported as unresolved. Pins are local references and do not copy the decision into another store.
- `plutos handoff on` enables one provisional checkpoint. The Stop handler can store a short Git revision, up to three tracked file names and an optional non-sensitive final line beginning `Plutos handoff: `. It ignores the rest of the answer and never opens transcripts. A checkpoint expires from use after seven days. A carried note keeps its original expiry. `handoff show` reads it, `handoff clear` drops it while leaving the feature enabled and `handoff off` removes it. For a durable agreed summary use `session-end`.

### Use a personal Markdown card

```sh
plutos brain link "/path/to/approved-card.md"
plutos brain status
plutos brain search "export policy"
plutos brain unlink "/path/to/approved-card.md"
```

Link individual trusted local UTF-8 Markdown files. `brain clear` removes all links for this project. The allow-list stays outside the checkout. A locally synced file is suitable. Plutos has no Drive connection and never writes back to a card. Linking exposes matching content to agents working on this project, including any model the host uses. Review the whole card first.

Up to eight cards, 64 KiB per file and up to 128 eligible lines per card keep the search small. Filtering skips many private, archived and code sections. It cannot certify that a file is safe. A matching project decision or fact takes precedence. Automatic retrieval can add at most two short sourced excerpts. Treat them as references to verify. A card never approves a decision.

A task brief can include one `brainReference` with a filename, line and query terms.
A task may have a relevant local decision and a separate source to check. A reference can
also point to a longer rule or to a short passage with independent support in its body.
The router compares the heading and body separately and skips ties. A reference supplies
no answer text. Verify the file, line and contents before relying on it.

Run `plutos --project-id ID brain search --root ROOT "topic"` at the same verified root.
If the MCP server advertises `linked` on `plutos_recall`, pass `linked: true` and the
topic as `text` with the same `projectId`. Older servers may ignore this option.
Search reads the current linked files. If the file or line has changed, check it again.
A project decision keeps priority over any linked text.

For a connected prompt hook, an operational request such as “Sort the parcels
in delivery order” can trigger a linked lookup even without a code command.
This path does not build a code graph. Without a matching linked source it
stays silent. A manual search gives a unique literal heading or opening phrase
of three or more words priority, then ranks the remaining results normally.

Short automatic excerpts remain limited to 240 characters. Manual verification may return a complete plain-text line of up to 960 characters including its heading. It uses the same total budget of 1,200 characters across at most five matches and reports partial coverage when the next result cannot fit. Filtering applies to the entire line. A line in a wrapped paragraph can be incomplete. Check the full passage in approved project documentation and test the documented behavior.

### Disconnect or recover

1. Use the same executable, project root and cache. Check `plutos doctor --agent codex` and preview `plutos uninstall --agent codex`. Substitute `claude` as needed. Review `managed`, `issues`, `backup`, `hookSources` and `mcpSources`. Keep a private copy of manual edits.
2. After reviewing an unblocked plan, repeat the uninstall command with `--apply`. The journal records hashes and insertion ranges. It can restore unchanged settings byte for byte and remove files created for the connection. It contains no original settings values. An edit, missing journal or failed inspection can block automatic removal.
3. If blocked, recover the original cache or preserve your edits and remove only the project’s specific Plutos handlers and MCP entry by hand. Review both files. Once those entries are gone, move only the specific stale journal named in the issue aside. Recheck `doctor` and compare the files. Restart the local client and inspect `/hooks` and `/mcp`. Independently registered entries can remain active.
4. For a guide or skill, preview `plutos guide --agent codex --remove` with the same `--skill` choice as before. Review it and append `--apply`. Modified or moved blocks require manual review. The CLI preserves customized skills.
5. Disconnecting preserves project decisions, earlier activity and independent local switches. Turn off or clear the optional features individually when retiring a project.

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
plutos session-start                          # handoff and recent active choices
plutos recall "image validation"              # active decisions, claims and sessions
plutos history "image validation"             # archived records too
plutos remember "Keep validation local"       # a decision
plutos claim "The decoder reads metadata"     # a fact
plutos supersede RECORD_ID "New decision"     # replaces a decision or fact and hides the old one
plutos show RECORD_ID                         # one record in full
plutos session-end "Reviewed the decoder. Next: check mobile input."
plutos check                                  # rebuild the index, list damaged or outdated records
```

### Query language

Prefer concise English terms for technical queries. Use Turkish when the source or project records are in Turkish. Keep names, code identifiers, versions and numbers unchanged. Answer in the user's language. For example, try `plutos recall "export copies"` against an English project. In a Turkish project start with the actual phrase from the decision. Regular English plurals such as `copy` and `copies` can match in memory searches. An English question ending in `?` uses stricter evidence checks than a keyword search. For example, `Where are signed receipts stored?` can match `The shared drive stores signed receipts.` Before reusing a keyword hit, verify the subject, action and qualifiers in the full record. Exact code symbols, numbers and user records stay unchanged. The English vocabulary is built in. See [Turkish hints](#turkish-automatic-hints) for optional Turkish vocabulary.

For a question like `Why did we disable guest profiles?`, a record that only says
`We disabled guest profiles` lacks a reason. The English check looks for evidence
such as `to prevent accidental sign-ins` in the visible excerpt. It can miss
implicit explanations. Check the original record before citing a motive.

If ordinary retrieval is inconclusive, the existing second pass compares up to
64 active candidates. A fallback for English explanations, named values and
locations requires a lead of at least two matched terms over the runner-up.
It skips truncated searches and keeps the usual project and identifier checks.

### When recall is empty

Use the actual checkout or project folder, not a render, source or output subfolder.
Without an explicit root, recall stops at the nearest recognized project boundary.
An explicit `--root` selects exactly that directory. Nested projects stay separate.
Verify the intended folder independently before trusting a new ID. If a trusted ID
already exists, keep it even on the first call. Replace ROOT and ID below.

```sh
plutos --project-id ID session-start --root ROOT
plutos --project-id ID recall --root ROOT "calendar header"
plutos --project-id ID recall --root ROOT --keywords "calendar violet"
```

Stop on project mismatch. Reconnect the intended checkout and never drop the ID to retry.
A new ID from an arbitrary folder cannot establish that it is the intended one.
With no prior ID, use `plutos session-start --root ROOT` at the verified root first.

CLI `recall` and `session-start` keep the `matches` array. MCP `plutos_recall` and
`session_start` keep the JSON array encoded in `result.content[0].text`.
Read optional `diagnostic.code` and `diagnostic.next` on the CLI or under MCP
`result._meta.diagnostic`. Older builds may omit both. Check errors first.
History retains its original format. The diagnostic field is omitted from hooks.

| Code | Interpretation and next step |
| --- | --- |
| `no_store` | No recognized local store here. Verify the root before initializing anything. |
| `empty` | No indexed local records. Check the approved project brief or an authorized linked card. |
| `no_match` | Records exist. Try a short topic once with `--keywords`. Bare recall asks for sessions only. |
| `unreadable` | Only warnings came back. Inspect `plutos check --root ROOT` in the verified project. |

A directory access failure or unsafe store is an error (CLI exit 2 or MCP `isError`).
Stop if access is denied. A readable match can coexist with a warning. Keep the match
and report incomplete coverage. A linked card can answer a query even with zero saved
decisions. Verify its file and line against the authorized original.

Recall does not import unsaved conversations. If evidence is missing, check the
original approved note or ask for the missing decision. Only save an authorized
decision. When useful, include a short source reference in the existing text, for
example `Use violet for the calendar header (design note §2, 2027-01-01).`
Keep the returned ID for `plutos show RECORD_ID`. The limit is 4,096 bytes per text.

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

A short CLI or MCP recall query ending in `?` uses evidence checks like a connected prompt. A bounded fallback can match an unambiguous local decision through a setting, a value or a common wording variant. It can decline to answer when the subject, requested property or a named variant is missing. For broad exploration use distinctive keywords, `plutos recall --keywords "the question?"`, or `keywords: true` on `plutos_recall`. A keyword hit can point to related material even if it cannot answer the question. Verify the source. Literal keyword search and archive search remain available.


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

If a single word misses, a unique adjacent-letter swap can appear as a folded
`suggestion`. It leaves `matches` empty. Verify the suggestion before searching again.

## Code

Use `context` for project decisions and handoffs. To locate an unfamiliar implementation,
pass the behavior in the original request to `lookup` once. It reads source text on demand.
Check the leading file and the `at` locations before editing. Keep explicit file, symbol
and test requests scoped to their targets.

```sh
plutos context ./src "Find the store imports"   # files and memory that fit a task
plutos lookup ./src saveThing                   # a file or symbol
plutos lookup ./src calls:saveThing             # call sites by exact spelling
plutos lookup ./src chain:applyDamage           # functions it can call
plutos lookup ./src impact:gameOver             # callers to check after a change
plutos lookup ./src 'impact:life.js#gameOver'  # choose a file for a repeated name
plutos lookup ./src "delete old sessions"       # code that fits a description
plutos search ./src saveThing                   # exact text
plutos snippet ./src lib/store.js saveThing     # a definition, or a line number
plutos callers ./src lib/store.js               # direct importers
plutos impact ./src lib/store.js                # everything that depends on it
```

The folder comes first; file paths are relative to it, with forward slashes. The analysis reads text and
never runs project code. It is most reliable for literal relative imports in JavaScript and TypeScript, and
can miss dynamic imports and path aliases. Treat results as candidates and check the file.

`calls:NAME` returns up to 32 candidate call lines as `file` and one-based `line`.
It compares exact case and skips recognizable declarations, strings and comments.
It does not resolve imports, receiver types or aliases. Different objects can use the
same method name. Some calls in interpolated strings and generic calls are missed.
Check `partial` for limits and use `snippet` to inspect the caller. This query also
works in `plutos_code_lookup` with `importersOnly` off.

Use `chain:` and `impact:` through lookup or the same MCP query. Each edge keeps
the original direction: `caller` at `file`:`line` calls `callee` at `target`:`targetLine`.
Depth 1 is direct. Reverse impact walks from the callee toward its callers. Use
`basis` to distinguish local names, files connected by imports, and weaker
`nameOnly` links across files. A duplicate root returns candidates for choosing
a path. Duplicate definitions within a file can still be ambiguous.

The scan runs on demand and returns at most 64 links across four hops. It keeps
one call line per pair and expands each function once. Inspect `partial` for
resource limits. Results are static candidates. The scan follows bare names in
recognized bodies and skips receiver calls, qualified names, and many dynamic
or aliased calls. For a wider list, use `calls:NAME`. Use `impact ROOT FILE` for
file-level dependents.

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

For a manual connection without a managed server, merge the `mcpServers` block from `plutos init` into your client's MCP settings. `plutos mcp ROOT` offers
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

### Manual legacy hook

Use the project connection above for a new setup. This two-event registration is for compatibility. Never add both registrations for the same events.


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

Short English and Turkish questions can retrieve decisions without a coding command. A question alone usually avoids code indexing. A prompt that also requests project work can include source candidates. Retrieval is lexical and may miss unfamiliar wording or a detail deep inside a record.

A bare hook keeps the earlier quiet startup by default, with explicit pins and handoffs able to add context. It can return a replacement notice or a short reminder after compaction. See **Existing bare hooks** above for enhanced behavior. Opt-in capture can keep the text of a short candidate. No transcript is collected by Plutos.

### Commands or files only

Put the text of `.plutos/brain/GUIDE.txt` in the agent's project instructions. An agent with file access only
can read `.plutos/brain/*.json` directly.

## Your data

- Each record is one JSON file in `.plutos/brain/`, plain text and readable without Plutos. Commit the folder
  to share it, or ignore it. A project set up by PLUT_OS 0.6 ignores `.plutos/` already.
- Records of PLUT_OS 0.6 (`docs/handoff/CONTEXT.json`, `CONTINUITY.md` and their archives) are read as they
  are and never changed. The 0.6 app does not read the new records.
- The index in the user cache folder holds copies of record texts and file names. Set `PLUTOS_CACHE` to
  another absolute folder outside the checkout or to `off` for cache-free basic reads. Turning off the cache does not erase existing files. Optional local state, managed installation and reliable undo require a writable external cache. Keep it private. A custom cache selected during install can be included in the local agent configuration.
- Text from memory and code is data, not instructions, and the output tells agents so. Do not store secrets.
- Follow **Disconnect or recover** before removing any program or cache. A public installation may also have a link at `~/.local/bin/plutos`. Check whether other projects use the same program and cache first.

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
