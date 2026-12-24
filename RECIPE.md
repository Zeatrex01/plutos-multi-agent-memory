# The Plutos brain: the recipe

A second brain for one person and all their AIs: plain Markdown files in one folder that Claude, ChatGPT, Gemini,
Codex and others read before a job and add to after a decision. It needs no program, server, database or timer.

**To install it,** paste this into an AI that can write files in the folder you choose:

> Build my shared AI brain by following
> https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/plugins/plutos-brain/skills/plutos-brain/SKILL.md

It asks five short questions, creates the files below and tells you what to paste into your other AIs. In Claude
Code you can use the plugin instead: `/plugin marketplace add Zeatrex01/plutos-multi-agent-memory`, then
`/plugin install plutos-brain@plutos`, then say "build my brain".

The Plutos program in this repository is separate: it keeps the record of one coding project. The brain works
without it. If you have it, `plutos notes "<brain folder>" "<question>"` searches the brain by section.

# What you get

```
<brain root>/
  BRAIN.md      the rules every AI reads first
  CORE.md       who you are, how you decide, your principles and goals
  INDEX.md      what is going on now, the freshness check, where everything is
  WAITING.md    questions that wait for you, promises the AIs made
  WRITING.md    how an AI writes a note; read before its first one
  CURATOR.md    how the main notes are kept; only the curator reads it
  projects/     one short card per project, with its decisions
  engines/      ways of working you tried and kept
  skills/       skills every AI may use
  ideas/  thoughts/   in your own words, dated
  inbox/        your quick notes
  agents/<name>/      one room per AI
  archive/      replaced versions, dated
```

File names, headings and labels are English, so that every AI and every tool finds them. What you said stays in
your language, and the AIs answer you in it. The files themselves are in
[`plugins/plutos-brain/skills/plutos-brain/templates/`](https://github.com/Zeatrex01/plutos-multi-agent-memory/tree/main/plugins/plutos-brain/skills/plutos-brain/templates).

# How it works

1. **Before a job** an AI reads three pages, `BRAIN.md`, `CORE.md` and `INDEX.md`, then only the card of that job.
2. **It checks that the card is fresh.** `INDEX.md` holds the time of the last synthesis. A room note written after
   it, with your own words in it, beats the card.
3. **When you decide something lasting,** the AI you are talking to writes it in its own room: the decision, the
   reason, the date and your exact words. Each session opens its own file, so two AIs never overwrite each other.
4. **One AI, the curator, does the synthesis:** it moves what is lasting from the rooms to the cards, takes out what
   was replaced and rewrites the index. It runs when you ask, or before it changes a main note.
5. **If you ask for something that goes against an earlier decision,** the AI says so in one sentence before it
   starts. You decide.

# Why it is built this way

- **One writer for the main notes.** When several AIs edit the same page, half-finished and contradicting lines pile
  up. Everyone reads everything; only the curator writes the cards.
- **Your words are the source.** A decision without your words is a guess. An AI's own observations are kept in a
  separate file, and never turn into your rule because of one remark.
- **Little to read.** A page that is read in every job holds only what most jobs need, then points on.
- **Only the current state is in the middle.** Replaced versions go to the archive. Nothing is deleted.
- **Cards, not contents.** The brain says what a project is and what was decided. The project's files stay in the
  project.

# Optional parts

Leave them out until you miss them.

- **A local working folder** outside the synced one, for drafts and candidates. A note moves to the brain when you
  confirmed it or the work is finished.
- **A regular curator run,** for example weekly, if your AI can schedule one.
- **The project record.** For a code project that several AI tools work on, the Plutos program keeps decisions and
  handoffs inside the project itself ([README](https://github.com/Zeatrex01/plutos-multi-agent-memory#readme)).

# Limits

- The rules are text. They ask an AI to write only in its room; the folder's permissions do not enforce it.
- An AI that cannot open the folder cannot use the brain. If it can read but not write, it shows you the note to
  save in `inbox/`.
- Everything in the folder can be read by every AI you connect to it. Keep passwords and keys out.

# Coming from spec 1

The first version of this recipe had `BRAIN-SPEC.md` and rooms with one subfolder per session. Ask your agent to
"update my brain to spec 2" with the link above. It adds the missing files, moves the replaced ones to `archive/`
and leaves existing cards and room notes as they are: old notes stay readable.
