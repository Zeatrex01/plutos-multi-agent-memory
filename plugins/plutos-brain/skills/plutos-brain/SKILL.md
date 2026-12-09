---
name: plutos-brain
description: Build or check the person's Plutos brain (a shared two-layer Markdown memory for one person and their AIs) from the Plutos recipe. Use when they ask to set up Plutos, a second brain or shared AI memory, or to check an existing brain against the recipe.
---

# Plutos brain

The recipe is in `references/RECIPE.md`. Read it before anything else. You build this person's own version of
it: their folders, their tools, their habits. Nothing is forced; keep it as small as they want.

# Steps

1. **Look first.** Ask where their brain lives if they have one, or search the folders they name for a
   `BRAIN.md`. If one exists, do not build a second: compare it with the recipe and report only real gaps.
2. **Ask once, in their language,** in one message, offering a default for each:
   - Cloud folder: a synced folder every AI can read (Google Drive, OneDrive, iCloud…), or none for now.
   - Local folder: on this computer, outside the synced folder and outside any git repository.
   - Curator: the one AI that writes notes (default: you).
   - Other AIs they use: each gets its own corner `agents/<name>/`.
3. **Build** the layout from the recipe in each folder they gave: `BRAIN.md` (spec version `1`, curator,
   agents, the rules in short), `BRAIN-SPEC.md` (the recipe's rules, adapted to their answers), `INDEX.md`
   (empty to start; you rewrite it after each pass) and the empty folders. Follow the recipe's example card
   and pointer line exactly. Write in English unless they ask otherwise;
   their own words stay in their language.
4. **Pointer lines.** For each AI they use, show the one line for its global instruction file
   ("Before any task, read `<brain root>/BRAIN.md` and follow it."). Write those files only after they say
   yes: they live outside the brain.
5. **Finish** with what you created and where, in two or three sentences. Name the optional parts
   (project record, session-history search, meaning search) only if they ask; each stays off until used.

# Rules

- Never delete or overwrite an existing file; replaced versions go to `archive/`, dated.
- Never copy project contents into the brain: one short card per main project, nothing more.
- No timers, no servers, no background sync.
