# Plutos Context 1.1.0

Optional guidance for hosts that support agent plugins. Import this directory by its plugin.json manifest or install only skills/plutos-recall in a compatible skill directory. Choose one copy. Keep an existing private configuration separate. No files are installed by cloning this repository.

With a trusted Plutos project connected, start a fresh conversation and ask which decision governs a change. Confirm that the agent reports a current scoped record and passes only the necessary brief to a delegated task. For an unrelated question it should skip recall. Activation depends on the host. This plugin registers no global hooks, reads no conversation database and grants no account access.

Thread checks require explicit host support and permission. Without them the skill can still use authorized project records. The optional Research extension can look for missing public evidence. It never needs access to other conversations.

Remove the imported plugin or skill to disconnect. This leaves the project and its records intact.
