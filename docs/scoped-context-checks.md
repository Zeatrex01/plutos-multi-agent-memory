# Project isolation checks

Use a temporary directory and synthetic decisions. Start each check at the exact checkout root.

- Initialize two projects with identical folder names in different parent directories. Use different values for one shared setting. Run `plutos session-start --root ROOT` in each and keep each returned project ID with its root.
- Run `plutos --project-id ID recall --root ROOT "setting"` using each matching pair. Only the assigned project's value should appear. Swap the IDs. The command should fail without returning records.
- Initialize a separate empty project inside a populated one. Bind the MCP server to the child. Check startup, recall and task context. The child must not receive the parent's markers. Unscoped CLI commands can discover ancestors from ordinary source subdirectories. Supply an explicit root and verified ID for handoffs.
- Link a disposable Markdown card in only one project. Verify that linked searches in the other project stay empty and that the wrong ID prevents reading or changing links.
- When a host provides conversation metadata, require matching owner, project, source and host. Discard missing or ambiguous bindings. A matching title alone is insufficient.

Local binding limits what Plutos returns. It does not restrict other filesystem access granted by the host. Use separate permissions or sandboxes for untrusted workers. See the [Context guide](../plugins/plutos-context/README.md) for integration options.
