---
id: writing
type: spec
title: How every AI writes here
created: {{DATE}}
updated: {{DATE}}
status: current
---

> Rules for this folder: read BRAIN.md first (spec 2).

# Your room and your file

- Write only in `agents/<your name>/`. Run the freshness check first; do not write what is already here.
- **One new file per session,** in the root of your room: `decisions-<YYYY-MM-DD>-<project>-<tag>.md`. `<tag>` is
  six random letters or digits, picked once per session, so that two sessions never write over each other.
  Example: `decisions-2026-03-14-notes-app-k7m2qx.md`.
- You may add to your own file later in the same session. Read it again first; if it changed, open a new file.
- Drafts go in a subfolder of your room. Images, video, builds and project files stay in the project's own folder.

# What counts as a decision

A direction, scope, name or cancellation, or a rule the person sets for the future: something that still holds in
some weeks and that another AI needs to know.

Not a decision: an instruction of the moment ("fix this", "add that"), progress, status, or your own guess. If you
are not sure, do not write it.

# Decision format

Someone who never saw the chat must understand the note months later without opening anything else.

    ## <project> · <YYYY-MM-DD> · <short title>
    Decision: <one full sentence>
    Why: <their reason in one sentence, or "not stated">
    Words: "<the person's own words, exactly>"
    Replaces: <title and date of the older decision, or "nothing">

- Newest note on top. Do not edit an older note in another file; name it in `Replaces`.
- `Lesson:` instead of `Decision:` for a correction that also holds for later jobs. If the person had to say it
  before, end the title with "(second time)".
- `Proposal:` for your own idea, in a separate note without `Words`.
- `Promise:` for something you said you would do later; `Kept: <date>` when it is done.
- A lasting fact about the person's life uses `Fact:`. Health, family, money and other people only when they ask.

# Your own notes about the person

These go in `notes-<YYYY-MM-DD>-<project>-<tag>.md`, never in a decisions file. Do not note every remark.

    ## <subject> · <YYYY-MM-DD> · <short title>
    Kind: Observation | Inference
    Note: <one full sentence>
    Basis: <which occasions, with dates>
    Limit: <where it may not hold, or a counter-example>

- An observation is one remark with its context. An inference compares at least two separate occasions.
- The basis is your own chats, never another AI's note. At most three notes a job.
- Use them to guess, never as the person's rule.

# Any document you write

- Search first. If a section on the subject exists, update it; do not start a second one.
- Start with the result or what the reader must do. Keep decision, proposal and measurement apart, and say what
  was not tested.
- One subject per heading. Numbered list for order, bullets for the rest, a table only to compare short fields.
