# Decision files inside a repository

Optional. For a project whose agents see only the repository, not the brain. Set it up when the person asks for it.
If the project already keeps its record with the Plutos program, leave this out: one place per project is enough.

1. Create `DECISIONS.md` and `decisions/WRITING.md` in the root of the repository from the two texts below.
2. Collect the person's lasting decisions for this project. The two or three that hold for every job stand on the
   index page itself, the rest in `decisions/<group>.md`. Group them by the job that needs them, so that one job
   opens one file, two at most.
3. Give each group one line in the index: the everyday words a request would use, and the newest date.
4. Load the index from the start files, at the top:
   - `CLAUDE.md`: a line with only `@DECISIONS.md`. The whole file is loaded in every job, so keep the index short and
     never import the group files.
   - `AGENTS.md`: "**First step, on every request:** before you plan, answer or change anything, read
     [DECISIONS.md](DECISIONS.md) and open the `decisions/` file it names for this job."
5. Try it with a fresh agent in a clone of the repository: give it a real request that goes against a decision and do
   not mention the decisions. It should open the right file first and say what the request goes against.

In a public repository everyone can read these files: nothing personal and no secrets.

# `DECISIONS.md`

```markdown
# Project decisions

What was decided for <project>, and why. This page is the index.

1. Before you plan, answer or change anything, open the file below that matches the request. Two subjects: open both.
   No match: this page is enough.
2. If the request goes against a decision, say so in one sentence before you start.

## Holds for every job

### <subject>

<the decision>

Why: <the reason, or "not stated"> (<YYYY-MM-DD>)

## Open before you work on

- **[<group>](decisions/<group>.md)**: <words a request would use>. Newest: <YYYY-MM-DD>

## When something is decided

Read [how to write a decision](decisions/WRITING.md) first, then write it in the matching file.
```

# `decisions/WRITING.md`

````markdown
# How to write a decision

1. **Is it a decision?** All three must be true: the owner said it or said yes to it, it will still hold in a few
   weeks, and another agent would get it wrong without it. Tasks, progress, fixes and your own ideas do not go here.
2. **Find its place.** Search `DECISIONS.md` and `decisions/` for the subject, also in other words. If it is there,
   rewrite that section; never add a second one. Git keeps the old text.
3. **New subject:** add a section to the file whose index line fits. Start a new file only when none fits, and add its
   line to the index.
4. **Write the section** like this:

   ```markdown
   ## <subject>

   <the decision, one to three sentences>

   Why: <the reason, or "not stated"> (<YYYY-MM-DD>)
   ```

5. **Update the index line:** the newest date, and the words that lead there if the subject is new.
6. **Check:** the subject stands in one place and the links open. Commit it together with the work.

When a file passes eight sections, merge related ones before you add another.
````
