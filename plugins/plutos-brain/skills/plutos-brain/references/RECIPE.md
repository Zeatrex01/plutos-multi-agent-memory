# Plutos: the recipe

Plutos is not an application you install. It is a recipe for a personal brain system that one person and
several AIs share. Your own agent reads this file, then builds its own version for you, with your folders,
your tools and your habits. Nothing here is forced: every part below the "Core" section is optional, and a
part stays only when use proves it.

The Plutos program (one executable, in https://github.com/Zeatrex01/plutos-multi-agent-memory) is an optional
reference implementation of the project-record part: decisions, session summaries and search. You do not need
it to follow the recipe.

# Core idea

- A brain grows through use. Keep only what use has proven; move the rest to an archive, never delete it.
- The brain holds decisions and one short card per project (what it is, where it lives, its stage, how
  current the card is). It never holds a project's own files: those stay in the project's repository or folder.
- Plain Markdown files with YAML frontmatter. No database, no server, no timer is required.
- One writer (the curator) for the brain's notes; every other agent writes only in its own corner.

# Two layers

| | Cloud brain | Local brain |
|---|---|---|
| Role | Long-term memory | Working memory |
| Holds | Identity, project cards, proven workflows and skills, ideas and thoughts the person kept, confirmed decisions, finished stages | Raw and in-progress work: notes, candidates, scan reports, session indexes |
| Where | A synced cloud folder every AI can read | A folder on the person's computer, outside the synced folder and outside any git repository |
| Read by | Every AI | Only AIs running on that computer |

The local brain is never synced up as a whole.

## Promotion: local to cloud

A note moves up only when one of these holds:

1. The person confirmed it (a decision, a fact about them, a workflow they approved). The note cites their words.
2. Work finished (a project finished a stage, a workflow moved from trial to proven).
3. A project card's facts changed (what it is, where it lives, its stage).

Everything else stays local. A note that turns out wrong moves to the archive.

# Layout

Same layout in both layers, so a note moves unchanged:

```
<brain root>/
  BRAIN.md        entry file: spec version, curator, agents, the rules in short
  BRAIN-SPEC.md   the full rules
  INDEX.md        list of what exists; the curator rewrites it after each pass, nobody else edits it
  identity/       facts and lessons about the person, each with a source
  projects/       one card per main project
  engines/        one card per repeatable workflow (trial or proven)
  skills/         one card per skill; a copied skill in skills/<name>/SKILL.md
  ideas/          one file per idea, in the person's own words, dated
  thoughts/       one file per thought or observation
  inbox/          the person's quick notes; the curator files them
  agents/<agent>/<slug>/   each agent's own corner
  archive/        replaced versions, dated
```

Hierarchy lives in frontmatter (`type`, `about`, `parent`), not in nested folders. Required fields on every
note: `id`, `type`, `title`, `created`, `updated`. Cards also carry `sources` and `status`
(`current`, `review`, `stale`, `unverified`, `archived`). A project card, for example:

```markdown
---
id: project-notes-app
type: project
title: Notes app
created: 2026-01-05
updated: 2026-02-10
status: current
sources: ["person, 2026-02-10", "repo README"]
---
> Rules: <brain root>/BRAIN.md (spec 1). Read it before changing this note.

What it is, where it lives, its stage, how current this card is.
```

# Writers

- **Curator:** one AI, named in `BRAIN.md`. Only it creates or changes notes, cards and `INDEX.md`.
- **Other agents:** write only in `agents/<agent>/<slug>/`, one file per finding. The curator merges what
  holds into notes and archives the agent file.
- **The person:** writes anywhere. Their words are the highest source.

# How an agent finds the rules

- `BRAIN.md` is the single entry file. Each agent's global instruction file (for example `CLAUDE.md`,
  `GEMINI.md`, `AGENTS.md`) gets one line: "Before any task, read `<brain root>/BRAIN.md` and follow it."
- Every note the curator writes starts, right after its frontmatter, with this pointer line, so a note found
  by search still names the rules: `> Rules: <brain root>/BRAIN.md (spec <n>). Read it before changing this note.`
- The spec version starts at 1 and goes up by one whenever the rules in `BRAIN-SPEC.md` change.
- At the start of every task the agent re-opens `BRAIN.md` and checks the spec version.

# When the brain is read and written

No timer. The curator's skill does it:

- **Session start:** read `INDEX.md` and only the cards the task needs; compare local and cloud.
- **Work finished or a decision confirmed:** ask the person once whether it goes up to the cloud brain; on
  yes, promote it by the rule above.

# Optional parts

Each part is off until the person turns it on, and stays only if use proves it.

## Project record

For a project several AIs work on: decisions, facts and session summaries inside the project's own folder
(`.plutos/brain/`), saved and searched by the Plutos program. `plutos notes` also searches this brain's
Markdown files by section.

## Session-history search

Planned, not yet part of the published application: searching the AI tools' own chat transcripts on this
computer, locally, secrets stripped.
Opt in per tool and folder. Use it to answer "where did we talk about X", never as a decision source.

## Meaning search

Only in the earlier 0.6 app: `plutos memory embed --model <name>` ranks its memory lookups with a local Ollama
embedding model. The Plutos program compares words, word endings and a small list of related words.

# What Plutos is not

- Not an agent runner: it starts no AI; the person opens each one.
- Not a store for project contents: those stay in their own homes.
- Not a game studio: game process lives in a separate kit.
