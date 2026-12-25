---
name: plutos-brain
description: Build, update or check the person's Plutos brain, a shared Markdown memory for one person and all their AIs. Use when they ask to set up a second brain or a shared AI memory, to update a brain to the current recipe, or to check an existing one.
---

# Plutos brain

You create one folder of Markdown files that every AI of this person reads before a job. The six root files and
a small checker come ready in `templates/`; `references/RECIPE.md` explains the design to the person. Speak the person's language.
File names, headings, labels and rules stay English; the person's own words stay in their language.

If you opened this page by its link, the templates are at
`https://raw.githubusercontent.com/Zeatrex01/plutos-multi-agent-memory/main/plugins/plutos-brain/skills/plutos-brain/templates/`
followed by the file name: `BRAIN.md`, `CORE.md`, `INDEX.md`, `WAITING.md`, `WRITING.md`, `CURATOR.md`, `check.py`. Take them word
for word; do not rewrite them from memory. If you cannot fetch them, stop and say so.

# Build

1. **Look first.** Ask whether a brain exists, or look for a `BRAIN.md` in the folder they name. If there is one, do
   not build a second: go to "Update or check".
2. **Ask once,** in one message, with your suggestion for each:
   - Where: a folder that all their AIs can reach (Google Drive, OneDrive, iCloud, or a plain folder if all of them
     run on this computer), and its name. If an AI they use cannot open that folder, say so before you build.
   - What to call them, and the language to speak.
   - Which AIs they use. Each gets a room `agents/<name>/`, a lowercase name such as `claude`, `chatgpt`, `gemini`.
   - Which one is the curator, the only writer of the main notes. Suggest yourself if you can write files there.
   - Their goals and main projects, in a few sentences of their own.
3. **Create** the folders `projects`, `engines`, `skills`, `ideas`, `thoughts`, `inbox`, `archive` and one `agents/<name>`
   per AI. Copy the six templates into the root as plain `.md` files, not converted to a cloud document format, and
   replace every placeholder:

   | Placeholder | Value |
   |---|---|
   | `{{PERSON}}` | what to call them |
   | `{{LANGUAGE}}` | the language to speak, in English: `Spanish` |
   | `{{CURATOR}}` | the curator's room name |
   | `{{AGENTS}}` | all room names, with commas |
   | `{{ROOT}}` | the full path of the folder on this computer; without one, its name and service |
   | `{{FOLDER_NAME}}`, `{{CLOUD}}` | the folder's name; the service, or `the folders of this computer (<full path>)` |
   | `{{DATE}}`, `{{TIME}}` | today, `YYYY-MM-DD`; now in UTC, `YYYY-MM-DD HH:MM` |
   | `{{FRESH_CHECK}}` | how to find changed room notes in this folder, see step 4 |
   | `{{SEARCH}}` | how to search this folder for a word, see step 4 |

   Copy `check.py` unchanged to `skills/brain-check/check.py`. Only the curator uses it, and it needs Python 3.

4. **Write the freshness check** for the place they chose, and run it once:
   - Folder on a computer: "list the files with their change times, in UTC, and compare them
     with the last synthesis."
   - Google Drive: one search, with the real folder ids of all rooms: `name contains 'decisions' and
     modifiedTime >= '<last synthesis, 2026-03-14T09:30:00Z>' and ('<id>' in parents or '<id>' in parents) and trashed = false`.
     The curator changes the time in it together with `Last synthesis`.
   - Another cloud: the shortest way its connector offers to list each room with change times.
   - Computer and cloud both: write both, one line each.

   **And the search,** tried once in the same way. It leaves out `archive/` and the rooms:
   - Folder on a computer: "search the `.md` files outside `archive/` and `agents/` for one word at a time." If the
     Plutos program is installed, add `plutos notes "<folder>" "<question>"`, once per main folder.
   - Google Drive: `fullText contains '<one word>' and ('<id>' in parents or '<id>' in parents) and trashed = false` with the real ids of
     the root, `projects`, `engines`, `ideas` and `thoughts`.
   - Another cloud: the search its connector offers, limited to the same folders where it can be.
5. **Fill in only what they told you:** goals and lasting facts (work, plans, habits) in `CORE.md` with their words and today's date, one card in
   `projects/` per main project in the format of `CURATOR.md`, one row in `INDEX.md` for each card. Leave the rest
   empty. Cards and summaries are in English, like the rules, with their words quoted as they said them. "The check" in
   `CURATOR.md` starts with the first change after this build. Do not search their files or chats for more unless they ask.
6. **Create the run record** `agents/<curator>/run-record.md` with the line `Status: idle · <UTC time>`.
7. **Check.** Run `check.py` on the folder until it says `OK to write`; if you cannot run it, follow "The check" in
   `CURATOR.md` by reading. Read the three
   start pages back from the folder itself, not from what you remember.
8. **Connect the other AIs.** `CURATOR.md`, "Connecting an AI", now holds the line and the text; put each AI's room name in
   the line. Show it
   and write it into an instruction file on this computer (`CLAUDE.md`, `AGENTS.md`, `GEMINI.md`) only after a yes.
   Give the text in one block to paste into the settings of the others.
9. **Finish** short: where the brain is, what to paste where, and how to try it: open another AI and
   ask "what are my goals?". It should answer from `CORE.md`.

# Update or check

1. Read its `BRAIN.md` and compare the layout and rules with the templates. Report only real gaps and what you
   would change. Change nothing before a yes.
2. If you are not its curator, stop at the report.
3. Before you change a file, put a dated copy in `archive/`. Keep their own rules, cards and words; add what is
   missing.
4. From spec 2 to 2.1: the note form and five questions now open `WRITING.md`; `BRAIN.md` has "Looking something up";
   `CURATOR.md` has "The check" and "The find test"; `check.py` is new. `notes-*.md` files are no longer written: they
   stay in their rooms as history, and each AI keeps one `view.md` instead. Lines in `CORE.md` marked (reading) stay
   only if the person confirms them.
5. From spec 1: `BRAIN-SPEC.md` goes to `archive/`, its rules now live in `WRITING.md` and `CURATOR.md`; rules the
   person added move there too. Old notes in rooms stay where they are. List them once in the first curator run,
   subfolders included.
6. If their root files have other names, keep one name per file and change every place that uses the old one,
   the texts pasted into other AIs included, in the same go.

# Decision files in a repository

Only when they ask that agents without access to the brain know a project's decisions: `references/PROJECT-DECISIONS.md`.

# Rules

- Never delete or overwrite a file without its copy in `archive/`.
- Never put passwords, keys, project files or media in the brain.
- Write nothing about the person that they did not say.
- No timer, server or background sync unless they ask for one.
