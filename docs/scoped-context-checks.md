# Context 1.2.0 verification notes

Local development build based on the public 1.3.0 core. This is not a published core release.

## Isolation

A synthetic parent had a palette decision. A new child had no records. With the original MCP server bound to the child, session_start returned no decisions but plutos_context_for_task returned the parent marker. With the patched server neither returned the marker. A mismatched projectId was rejected before a response could include records. The CLI keeps ancestor discovery for unscoped source subdirectories. Use the local ID guard and an explicit root for delegated work.

The metadata helper was tested on synthetic host records, including different hosts, absent project IDs, duplicate thread IDs, and identical titles. These are filter tests. No live cross-account isolation claim is made. Local path binding cannot restrict an agent's independent filesystem access. Host permissions and per-project sandboxing are still necessary for untrusted agents.

## Human-language tasks

Fresh agent contexts were given an exact test project and asked for an approved visual decision without mentioning Plutos. Each test used synthetic records. The agents reported their commands. This is a small diagnostic sample, not an activation rate estimate.

- Three initial Codex tasks used the CLI. Two selected distinct palettes in separate same-named projects. The third reported no decision in an empty project. These runs used the previous installed core during the plugin transition.
- After the local core update, one Codex task got the correct answer from the raw record without invoking the CLI. With a project guide installed, two additional tasks used session-start and guarded recall, including a decision that replaced an earlier one. No causal attribution to the guide alone is possible.
- Separate negative handoff control with an explicitly supplied incorrect ID stopped on the first command with exit code 2. This control was not a blind activation test.
- Windows Antigravity CLI with a Gemini model and temporary project-local skill used session-start and recall and selected the assigned project's palette. Its installed core was 1.3.0. No Windows core upgrade, GUI test or proof of automatic invocation in every session.
- Codex CLI installed the local marketplace plugin into a temporary profile. The private workspace plugin was read back after update. Antigravity strict validation and Claude Code directory validation passed. Claude reported a missing icon. No Claude inference, store review or public deployment.

## Local checks

- Rust tests, 236 passed. Clippy passed. Research integration, 6 passed.
- Python packaging, selection and signed update tests, 11 passed. Update tests used disposable Git repositories and signing keys. No production key or signed Context feed was installed.
- No added Rust dependencies. Linux executable grew from 4,965,928 to 4,971,144 bytes compared with the previously installed build. Both report core 1.3.0. Do not identify scope support from the version alone.

Linux CLI medians in milliseconds, including process startup. Both binaries copied to the same temporary directory. Shared isolated cache, 512 small JS files across 64 directories and one decision. Six warmups then 100 alternating pairs per command. Each response had to contain the seeded decision. Unscoped commands were used for compatibility. Local timing varies with load.

| Command | Installed baseline | Candidate |
| --- | ---: | ---: |
| session-start | 6.31 | 6.57 |
| recall | 8.99 | 9.37 |
| context | 13.52 | 14.76 |
