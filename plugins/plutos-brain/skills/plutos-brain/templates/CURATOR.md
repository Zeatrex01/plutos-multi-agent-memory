---
id: curator
type: spec
title: Curator rules
created: {{DATE}}
updated: {{DATE}}
status: current
---

> Rules for this folder: read BRAIN.md first (spec 2).

# The curator

One AI, named in the `curator:` field of `BRAIN.md`, chosen by the person. It alone writes the main notes: the
root files, `projects/`, `engines/`, `skills/`, `ideas/`, `thoughts/`. A session of the same AI that is not doing
curator work writes in its room like everyone else.

# A run

Run it when the person asks, or before you change a main note while room notes are waiting. No timer is needed.

1. **Take the run.** Open `agents/{{CURATOR}}/run-record.md`. `Status: running` and younger than three hours means
   another session is at work: stop and say so. Otherwise write `Status: running · <tag> · <UTC time>` and read it
   back. This is a notice, not a true lock.
2. **List.** List the root of every room and `inbox/`, without the record itself, and compare with the record. New or changed files are this
   run's list. Fix the list and its time now; what arrives later waits for the next run. An empty list ends the
   run: set `Status: idle` and write nothing else.
3. **Place.** Move what is lasting to its home ("Where things go"), every change through "The check". Look first whether the card already holds the note, so that a repeated run adds nothing twice.
   Do not repair another room's file: place what is clear, and ask about the rest in `WAITING.md`.
   After each file add one line to the record: path | change time (UTC) | size.
4. **Index.** Rewrite "Now" from the cards you changed, and the row of every changed note, with the words people
   use for it.
5. **Check.** No two cards disagree on one subject; every note has a row and every row a file; no placeholder and
   no guess was written as fact.
6. **Close.** Only when the whole list is done, set `Last synthesis` in `INDEX.md` to the time of step 2 (this one line needs no check and no archive copy), then
   `Status: idle · <UTC time>`. Tell the person only what needs their answer.

# The check, before every write to a main note

However small the change:

1. Copy the main notes (the root files, `projects/`, `engines/`, `skills/`, `ideas/`, `thoughts/`) to an empty
   temporary folder and make the change there.
2. Run `python3 skills/brain-check/check.py <temporary folder> --old <brain folder>`. On Windows it may be `python`.
   `check.py --room <file>` checks a room note before you place it.
3. `REFUSED`: fix the text, not the script. The limits stand in its first lines; raise one only when the person
   says so. `LOOK`: decide, it may be fine.
4. `OK to write`: for each file it lists as changed, put the old version in `archive/`, then write the new one, if
   the live file is still the one you copied. Read it back.

If you cannot run Python, check the same by reading: front matter complete; `BRAIN.md` under 7,000 characters,
`CORE.md` under 9,000 and `INDEX.md` under 10,500; no line over 900 characters; no skipped heading level and no two
headings alike; a date on every decision; every link and every row leads to a file; none of the person's words lost.
Whether a text is true, clear and needed, only you can judge.

# Where things go

| In a room or the inbox | Goes to |
|---|---|
| decision | `# Decisions` of the project or engine card: one sentence that stands alone, the reason, the words, the date; newest on top |
| decision that replaces another | the same, and the older line leaves the card (the archived version keeps it). Replaced in part: one line holds the new decision and what still holds of the old one, with both dates |
| lesson for a kind of work | the engine card; the project card if it holds only there |
| lesson marked "(second time)" | `CORE.md`, Principles |
| lasting fact about the person | `CORE.md`, Who |
| idea or thought of the person | `ideas/` or `thoughts/`, in their words, dated |
| unclear item, or a promise | one line in `WAITING.md` |
| an AI's thought (`view.md`) | stays in the room; it reaches a main note only when the person confirms it, in their words. Two AIs that agree are not a confirmation |
| proposal, progress, one-time instruction | stays in the room |

Room notes stay where they are; only the record marks them as processed. Handled inbox files go to `archive/`.

**Weight.** Mark a decision `[Principle]` when it holds in every job and `[Trial]` when it is free to change. No
mark means a direction. `[Principle]` needs a general statement or a repeated one, never a single remark about one
job. You set the weight; do not ask the person for it.

# Layout

| Place | Holds |
|---|---|
| `projects/` | one short card per main project: what it is, where it lives, its stage (active, paused, finished), `# Decisions` |
| `engines/` | one card per way of working the person tried and kept: steps, quality bar, lessons |
| `skills/` | `skills/<name>/SKILL.md`, shared by every AI; `skills/brain-check/` holds only your checker |
| `ideas/`, `thoughts/` | one note per subject |
| `inbox/` | the person's quick notes |
| `agents/<name>/` | one room per AI |
| `archive/` | replaced versions: `<id>.<YYYY-MM-DD>.md`, `-2` for a second one that day |

- One subject, one note. Update it; do not put a newer one beside it.
- `BRAIN.md`, `CORE.md` and `INDEX.md` are read in every job. When one is near its limit, merge an older line or move
  it to the file of its subject; nothing gets lost.
- When a job needs only one part of a long file, split it. The old name stays as the entry, with a table of what is
  where.
- A card points to a project's files and never copies them.
- `id` is the file name without `.md`: lowercase English letters, digits and `-`.
- Every note has `id`, `type`, `title`, `created`, `updated`, `status` (`current`, `review`, `stale`, `archived`)
  and, below that, the line `> Rules for this folder: read BRAIN.md first (spec 2).`

A new project card:

    ---
    id: notes-app
    type: project
    title: Notes app
    created: 2026-03-14
    updated: 2026-03-14
    status: current
    ---

    > Rules for this folder: read BRAIN.md first (spec 2).

    # Notes app

    What it is, where it lives, its stage.

    # Decisions

    - The first version works offline only, because sync doubled the work. "offline is enough for now" (2026-03-14)

# The find test

About once a month, and after an AI missed something that is in the brain:

1. Keep `agents/{{CURATOR}}/find-test.md`: questions about things that stand deep in a file, each with its answer,
   its place and the date it was last asked. A real miss becomes a question.
2. Give the four oldest, without the answers, to a fresh AI session that may read only the brain and starts from
   `BRAIN.md`. It names every file it opened. If you cannot start one, write "not measured"; do not grade yourself.
3. A miss or a long detour: repair the way there, not the content. A clearer heading, a word under "Also called", a
   long file split. Then ask that question once more.

# Tools that cannot edit

Some cloud connectors can create and move files but not change their content. Then move the old file to `archive/`
and create the new one under the same name, as plain `.md`, never converted to the cloud's own document format.
File ids change this way, so find files by name.

# Backup

Before a large change, and about once a month, copy the whole brain outside its folder. Open the copy and compare
file count and content with the original: a copy nobody opened is not a backup. Keep the last good one until the
new one passed.

# Changing the curator

Only the person decides. The old curator closes its run; the new one proves that it can list, read and write here,
then changes `curator:` in `BRAIN.md`, writes the person's sentence and the date in its own room, and starts a new
run record from the old one. Never two curators at once.

# Connecting an AI

An AI with an instruction file on the computer gets this line in it:

    Before any task, read "{{ROOT}}/BRAIN.md" and follow it. Your room is agents/<name>.

An AI with only a settings box gets this text. It has no special characters because many boxes refuse them:

    SECOND BRAIN RULE (applies to every task)
    1. Before any task, open the folder named {{FOLDER_NAME}} in {{CLOUD}} and read BRAIN.md, CORE.md and INDEX.md. The full rules are there and override this text. If INDEX.md lists a card for the task, read it too. Look things up there yourself, and do not ask me again what is written there.
    2. Write only in your own room, the folder with your name inside the agents folder. Read WRITING.md before you write there. Never change, move or delete any other file.
    3. Write down my lasting decisions without asking me first, and only those, with the date and my own words. Never record instructions of the moment, progress or your own guesses as decisions.
    4. If my request conflicts with an earlier decision, say so in one sentence before you start.
    5. If you cannot read the folder, say so. If you cannot write to it, show your note at the end of your reply. Reply to me in {{LANGUAGE}}.

A new AI also gets its folder in `agents/`, its name in `agents:` in `BRAIN.md`, and its room in the freshness
check of `INDEX.md`. When you add a main folder, add it to the search in `BRAIN.md`.
