# Plutos Context 1.2.3

Use one installation per host. This optional skill helps an agent recover a project's decisions before a new task, a resumption or a handoff. Cloning the repository does not enable anything. No account access, background service or global hook is installed.

## Install

- **Codex** — Add this checkout as a marketplace with `codex plugin marketplace add .`, then install `codex plugin add plutos-context@plutos`. Check `codex plugin list`. The local marketplace tracks the checkout you supply.
- **Claude Code** — Add the reviewed checkout with `/plugin marketplace add ./path-to-checkout`, then `/plugin install plutos-context@plutos`. Use Claude Code's marketplace update controls for a remote marketplace. A local checkout must be refreshed separately.
- **ChatGPT** — In a workspace with plugin import available, use the portable ZIP. An import provides guidance only. A host must separately authorize access to project records or tools. This is not a GPT Store listing.
- **Antigravity** — Extract the portable ZIP into a new directory. Check it with `agy plugin validate PATH --strict --json` and install with `agy plugin install PATH` on compatible versions. Alternatively place only `skills/plutos-recall` under the project's `.agents/skills/`.

Use project hooks where supported. On a host without hooks, `plutos guide --agent codex --root ROOT` previews a project-specific startup instruction. Use `--apply` to accept it, or substitute `gemini` or `claude`. Restart the client and verify that it sees one skill. Ask what decision governs a change, without naming the plugin. Verify the returned record against the exact project. Try a second project with a conflicting decision and a third without one. Hosts decide when to load skills. For event-driven local startup see the [project hooks](../../lite/README.md). Do not register duplicate hooks.

## Scope and handoff

Use `plutos session-start --root ROOT` at a verified project root. With a scope-aware build, retain its projectId privately for this checkout and pass it to the next agent. For example, substitute the returned value and the same absolute directory below.

```sh
plutos --project-id ID recall --root ROOT "release palette"
plutos --project-id ID context ROOT "update the launch screen"
```

MCP clients can read `result._meta.projectId` from `session_start` and supply it in tool arguments. A mismatched ID stops the call. Omission retains legacy behavior. The ID is a digest of the canonical local directory, not a permission, global identity or content fingerprint. It changes across moves and can be reused if a directory is replaced. Reconfirm the binding after checkout changes. Core 1.3.0 lacks this guard. Avoid using its code context in a fresh child of another project.

Host conversation IDs are independent. The optional standard-library helper `skills/plutos-recall/scripts/select_threads.py` consumes only JSON metadata on stdin. An authorized integration must supply records from one principal, with a `current` object and at most 20 `threads`, each containing `id`, `source`, `hostId`, `projectId`. It emits only unique other thread IDs in the same scope. It cannot intercept host calls. Missing or ambiguous identity means skip automatic conversation reads. Never include transcripts. Without chat access, use scoped project evidence.

## Query language

Prefer concise English terms for technical queries. Use Turkish when the source or project records are in Turkish. Keep names, code identifiers, versions and numbers unchanged. Answer in the user's language. For example, a Turkish request about an English API can use `retry policy` locally. Use the recorded Turkish wording to check a Turkish decision. Context does not translate records or forward them to Research.

## Build and update

Run `python3 scripts/package-plugins.py NEW_DIRECTORY` at the repository root for portable and Claude ZIPs with checksums. See [standalone signed updates](../../docs/plugin-updates.md). Remove the plugin through its host to disconnect. Local records remain in place.
