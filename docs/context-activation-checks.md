# Check Context activation

Use temporary projects with invented records for this check. Never include personal notes, conversation transcripts, project IDs or local paths in an issue or a release.

1. Install one copy of the [Context skill](../plugins/plutos-context/README.md). Restart the client. Inspect its active skills, hooks and MCP tools.
2. Create three disposable checkouts. Record different approved values for the same setting in the first two. Leave the third empty.
3. Start a new conversation in each project. Ask which setting applies. Check both the answer and the observed command or tool call. A correct answer alone cannot establish that recall ran.
4. Repeat with an independent agent. Verify the project binding before handing over the task. A connected subagent can receive a bounded list of local decisions. Its parent's session summary stays private.
5. Link a synthetic Markdown card with a separate rule in the first project. Ask for work that requires the rule. If the agent receives a file and line, check that it reads the current source. Edit the rule, then revoke the link and repeat. A reference should never be treated as approval.

Hosts control discovery and invocation. Testing an event directly verifies the handler, while observing the client is necessary to establish automatic activation. Check [project isolation](scoped-context-checks.md) separately. Optional [signed updates](plugin-updates.md) require an independently verified public key and a configured feed.
