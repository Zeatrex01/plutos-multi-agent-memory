# The Plutos brain: the recipe

A second brain for one person and all their AIs: plain Markdown files in one folder that Claude, ChatGPT, Gemini,
Codex and others read before a job and add to after a decision. It needs no server, database or timer, and no program;
one small Python script helps the curator check its work.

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
  skills/       skills every AI may use, and the curator's checker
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
   it, with your own words in it, beats the card. What the index does not name, it searches for by itself.
3. **When you decide something lasting,** the AI you are talking to writes it in its own room: the decision, the
   reason, the date and your exact words. Each session opens its own file, so two AIs never overwrite each other.
4. **One AI, the curator, does the synthesis:** it moves what is lasting from the rooms to the cards, takes out what
   was replaced and rewrites the index. It runs when you ask, or before it changes a main note. A checker refuses a
   change that would make a start page too long, lose a date or break a link.
5. **If you ask for something that goes against an earlier decision,** the AI says so in one sentence before it
   starts. You decide.

# Why it is built this way

- **One writer for the main notes.** When several AIs edit the same page, half-finished and contradicting lines pile
  up. Everyone reads everything; only the curator writes the cards.
- **Your words are the source.** A decision without your words is a guess. Each AI keeps its own thoughts about you on
  one page in its room, at most ten; none of them becomes yours until you confirm it.
- **Little to read.** A page that is read in every job holds only what most jobs need, then points on.
- **It must work without any tool.** An AI often reads only the top of a long file. So the start pages have a limit, a
  long file is split and says what is where, and now and then the curator lets a fresh AI look for things and repairs
  the way to what it missed.
- **Only the current state is in the middle.** Replaced versions go to the archive. Nothing is deleted.
- **Cards, not contents.** The brain says what a project is and what was decided. The project's files stay in the
  project.

# Optional parts

Leave them out until you miss them.

- **A local working folder** outside the synced one, for drafts and candidates. A note moves to the brain when you
  confirmed it or the work is finished.
- **A regular curator run,** for example weekly, if your AI can schedule one.
- **Decision files in a repository,** for agents that see the code but not your brain: a short `DECISIONS.md` as an
  index and one small file per subject. Ask your agent for them, or read
  [how to set them up](https://github.com/Zeatrex01/plutos-multi-agent-memory/blob/main/plugins/plutos-brain/skills/plutos-brain/references/PROJECT-DECISIONS.md).
- **The project record.** For a code project that several AI tools work on, the Plutos program keeps decisions and
  handoffs inside the project itself ([README](https://github.com/Zeatrex01/plutos-multi-agent-memory#readme)).

# Limits

- The rules are text. They ask an AI to write only in its room; the folder's permissions do not enforce it.
- An AI that cannot open the folder cannot use the brain. If it can read but not write, it shows you the note to
  save in `inbox/`.
- Everything in the folder can be read by every AI you connect to it. Keep passwords and keys out.

- A chat that is already running does not notice a decision made in another one until it looks again.
- Chat apps cannot be forced to read the brain. The pasted text asks them to.

# What was tried, and what was not

Small trials in December 2026, all with Claude, so read them as "it can work", not as proof:

- With an invented person, a fresh agent built the brain from the instructions. A second one, in another room, found a
  decision at the end of a long card, said that a request went against an earlier decision, and saved the new decision
  without being asked. A third one, as curator, moved it to the card and archived the old version.
- In the brain this recipe comes from, a small model without a search tool answered 11 of 12 questions before long files
  were split and 12 of 12 after, and read about 13 percent less.
- With decision files in a repository, fresh agents opened the right file first in 8 of 8 tasks that needed one, and said
  that a request went against a decision before starting in 5 of 6.

Not tried: ChatGPT or Gemini building or using a brain made from these templates, a brain in a cloud folder made from
them, the `view.md` page over several weeks, and the monthly find test over time.

# Coming from an older version

Ask your agent to "update my brain to the current recipe" with the link above. It reports first and changes nothing
before your yes. From spec 2 it adds the search section, the check and the find test, and replaces the observation
notes with one page per AI.


Spec 1 had `BRAIN-SPEC.md` and rooms with one subfolder per session. The update adds the missing files, moves the
replaced ones to `archive/` and leaves existing cards and room notes as they are: old notes stay readable.
