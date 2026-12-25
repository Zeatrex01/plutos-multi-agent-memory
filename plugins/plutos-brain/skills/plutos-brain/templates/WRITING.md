---
id: writing
type: spec
title: How every AI writes here
created: {{DATE}}
updated: {{DATE}}
status: current
---

> Rules for this folder: read BRAIN.md first (spec 2).

# The note

Every decision has this form, in your own room, in the file
`agents/<your name>/decisions-<YYYY-MM-DD>-<project>-<tag>.md`:

    ## <project> · <YYYY-MM-DD> · <short title>
    Decision: <one full sentence>
    Why: <their reason in one sentence, or "not stated">
    Words: "<the person's own words, exactly>"
    Replaces: <the older decision and its date, "in part" if some of it still holds, or "nothing">

Write the note in English and the words in the language they used. Before you save it, answer these five. One "no": fix it, or do not write it.

1. Will it still hold in some weeks, and does another AI need it?
2. Are the words exactly theirs, and is the date there?
3. Would someone who never saw the chat understand `Decision` and `Why`?
4. Did you search the brain, and is it not there yet?
5. Is it one decision, in lines short enough to read at a glance?

The curator does not place a note that breaks the form.

# What counts as a decision

A direction, scope, name or cancellation, or a rule the person sets for the future.

Not a decision: an instruction of the moment ("fix this", "add that"), progress, status, or your own guess. If you
are not sure, do not write it.

# Your room and your file

- Write only in `agents/<your name>/`. A room belongs to one memory, not to one brand: two accounts of the same AI
  that do not share a memory have two names and two rooms.
- **One new file per session,** in the root of your room. `<tag>` is six random letters or digits, picked once per
  session, so that two sessions never write over each other. Example: `decisions-2026-03-14-notes-app-k7m2qx.md`.
- You may add to your own file later in the same session, newest note on top. Read it again first; if it changed,
  open a new file. Do not edit an older note in another file; name it in `Replaces`.
- Drafts go in a subfolder of your room. Images, video, builds and project files stay in the project's own folder.

# Other notes

They use the same heading line and go in the same file.

- `Lesson:` instead of `Decision:` for a correction that also holds for later jobs. If the person had to say it
  before, end the title with "(second time)".
- `Proposal:` for your own idea, in a separate note without `Words`.
- `Promise:` for something you said you would do later; `Kept: <date>` when it is done.
- `Fact:` with `Words:` for a lasting fact about the person's life. Health, family, money and other people only when
  they ask.

# Your view: `view.md`

One page in your room with your own thoughts after working with the person: how you understand them, ideas that fit
them, how you would do a job. At most ten thoughts. It is an opinion, never the person's word.

- Take no notes for it during a job. After a job, and only if the page is missing or older than seven days, look
  back at your own chats and rewrite it. Nothing new to say: leave it alone.
- Leave out quotes, decisions, a single remark turned into a trait, and anything about health, family, money or
  other people. Say where you are not sure.
- Search the brain for each thought, and for its opposite. Already there: drop it. The opposite is there: drop it,
  or name what it contradicts.

# Any document you write

- Search first. If a section on the subject exists, update it; do not start a second one.
- Start with the result or what the reader must do. Keep decision, proposal and measurement apart, and say what
  was not tested.
- One subject per heading, and no skipped heading level. Numbered list for order, bullets for the rest, a table
  only to compare short fields. No long line that holds several rules.
- An AI often reads only the top of a long file. If a job needs one part of it, split it: the old file name stays
  as a short entry that says what is where.
