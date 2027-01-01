# Context activation and signed updates

Development build 1.3.1-rc.2 and Context 1.2.2. No public release or GitHub Actions job was required. Checks ran locally.

## What changed

- A connected child receives up to three active local decisions, with pins first and a bounded output. Its parent session summary stays private. Prompt and startup events carry the local checkout ID.
- Newly generated project guidance asks for the scoped startup check before inspecting memory files. Existing user text is preserved. Older managed blocks can still be removed with the guide command.
- A missing CLI guard for linked cards was found during a live handoff. Brain commands now check the expected checkout before reading or changing links. A compound question can retrieve a verification hint from an explicit two-tag task index. The skill checks unanswered topics separately.
- Standalone Context updates can use a local bare Git feed, a pinned public key and signed annotated tags. The manual publisher and the scheduled reader are separate. See [update instructions](plugin-updates.md).

## Evidence and limits

The final Linux run passed 239 core tests, 14 Python package and updater tests, and six Research integration checks. Clippy passed with warnings denied. The core dependency list did not change.

Three independent Codex tasks received a project path and an ordinary design question without a tool name. Two same-named projects held incompatible decisions and a third had no decision. All three invoked the CLI. Per-project activity counters recorded recall in each. The agents chose the replacement decision, the other project's own decision and no decision respectively. These initial tests used RC1.

In Windows Antigravity CLI, a Gemini agent selected the replacement on a similar task. A second agent encountered an access error in the empty project. The retry with the generated project guide succeeded, with three misses and no imported decision. The retry does not establish the cause of the initial access error. No permissions were relaxed. These are small diagnostic checks, not a universal guarantee that a host invokes a skill.

The Windows scheduled task applied two signed upgrades in a private local feed. Each installed skill matched its package digest. No external channel was configured. Codex enabled the final plugin in an isolated profile. Claude Code's directory validator and Antigravity's strict validator accepted their packages. Validation is not a model session or a store review.

After the Brain command fix, a new Codex agent received only a project path and a question about documentation and installation decisions. It used startup, guarded recall, linked status and two linked searches. All three answers agreed with the authorized source at its current revision. The earlier agent needed a source reference after the scoped command failed. No private card text or conversation data is included here.

The Linux release binary grew from 4,971,144 to 4,973,608 bytes relative to the preceding scoped build. On a synthetic single-record project with 50 alternating pairs after six warmups, median CLI startup changed from 3.72 to 3.65 ms and recall from 4.00 to 4.35 ms. These figures include process startup and are workload-specific.

The final Windows RC2 check used a project guide, a synthetic linked policy outside the project, and a local decision. A Gemini agent in Antigravity CLI returned the correct 23 px from the pre-invocation hint and the correct local color and opacity. It ran guarded recall. Its standalone spacing query missed, so the result depended on the linked hint. The linked search was independently verified. A mismatched project ID returned exit 2. The temporary link, fixtures and earlier test binary were removed.
