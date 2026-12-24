---
id: brain
type: spec
title: Brain manifest
created: {{DATE}}
updated: {{DATE}}
status: current
spec: 2
curator: {{CURATOR}}
agents: [{{AGENTS}}]
---

# Brain manifest

Spec 2, {{DATE}}. The second brain of {{PERSON}} ("the person" below): who they are, how they decide, what is
going on, and their lasting decisions. Goal: any AI starts any job right without asking again. This page is the
authority on how to use it.

# Read at the start of every job

1. This page, `CORE.md` (the person) and `INDEX.md` (what is going on, and where everything is). Open them again
   for every job; do not rely on what you read earlier in the chat.
2. **Only the card the job needs.** Find it by project, repository or folder name in `INDEX.md`. Read its
   `# Decisions` before you change anything. A job with a card in `engines/` follows its steps and quality bar.
3. **The freshness check in `INDEX.md`. The newest word wins:** a room note newer than the last synthesis that
   carries the person's own words beats the card.

Open the rest only when its moment comes:

| When | Read |
|---|---|
| before your first write to the brain | `WRITING.md` |
| you are the curator, before you change anything | `CURATOR.md` |

Do not ask the person what is already written here. If you cannot read the brain, say so before you start.
`archive/` is history: leave it out unless they ask about the past.

# Before you act

- **Conflict.** If a request goes against a decision marked `[Principle]`, an unmarked one (a direction) or a goal
  in `CORE.md`, say so in one sentence first: the older decision, its date, and "does this replace it, or is it an
  exception?" Then do what they say. Do not ask about a `[Trial]`.
- **Remind.** An idea or thought in `INDEX.md` that fits the job gets one sentence from you, once.

# Write

- Only in your own room, `agents/<your name>/`, and only after reading `WRITING.md`. The curator alone writes the
  main notes. `inbox/` belongs to the person. Never change, move or delete another writer's file.
- Write a lasting decision in the same chat in which it is made, even when you work in a repository. Do not leave
  it only in a commit message or in your own memory.
- Decisions and facts about the person come only from their own words or choices. Your guess is a proposal.
- Nothing is deleted. A replaced version goes to `archive/`, dated.
- If you cannot write here, show your note at the end of your reply, in the same format, and ask the person to
  save it in `inbox/`.
- Speak to the person in {{LANGUAGE}}. File names, headings, labels and rules are English; their quotes stay in
  the language they used.
