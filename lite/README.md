# PLUT_OS Lite

A standalone Rust program for agents. No dashboard, Node.js, npm, ripgrep installation or background service is required. Git is optional and supplies branch and working tree information for context. The original application is unchanged.

## Build

Use stable Rust 1.88 or newer from this directory.

```sh
cargo test --locked
cargo build --locked --release
```

Copy the executable from `target/release/plutos-lite` (add `.exe` on Windows) to a trusted directory outside the project being analyzed. To link the MSVC runtime statically, set `RUSTFLAGS=-C target-feature=+crt-static` before building on Windows MSVC.

## Use

```sh
plutos-lite index ./src
plutos-lite callers ./src lib/store.js lib/metrics.ts
plutos-lite impact ./src lib/store.js
plutos-lite lookup ./src saveThing
plutos-lite search ./src saveThing
plutos-lite context ./src "Find the store imports"
plutos-lite mcp ./src
```

Commands print JSON. Paths use forward slashes relative to the selected root. The stdio MCP server binds to one root for its lifetime. Set the server command to the absolute executable path with arguments `["mcp", "/absolute/path/to/src"]`. It exposes `plutos_code_lookup`, `plutos_context_for_task`, `plutos_search` and `plutos_impact`. Use `{"importersOnly":true,"query":["lib/store.js"]}` for direct file importers. Avoid registering two servers with overlapping tool names in the same client.

For Codex, use the absolute executable path followed by `hook` for SessionStart and UserPromptSubmit. Review both commands in the client before trusting them. Replace equivalent context hooks to avoid double execution. SessionStart resets the session cursor. The first recognized project request gets a short brief, and unchanged repeats are suppressed. Hooks choose the working directory or its src subdirectory. For another scope, run context with the intended directory. Paths and repository notes are data, never authorization to act.

## Boundaries

- The scanner resolves literal relative JS/TS imports, re-exports, require calls, selected asset references and simple extension or index-file resolution. It reports file relationships, not function calls. It is a lexical scan. Computed paths, aliases, package resolution, language-specific syntax and generated code may be missed. Confirm changes in the source.
- Search returns up to 32 file/line matches. Lookup ranks paths and common declarations. Static impact follows reverse edges transitively. The project must fit the scan bounds (12,000 supported files, 50,000 entries, depth 40, 4 MB per source and 64 MB per refresh). Narrow the root if necessary.
- Graph data is kept outside the project under the local application cache. Set `PLUTOS_LITE_CACHE` to a private absolute directory or `off` to disable disk storage. The cache contains paths, symbol names, literal references and timestamps. Each request checks file membership, size and modification time. Edits preserving both size and timestamp can escape detection. Clear the derived cache or use `off` for a fresh process. Hidden paths, links and common dependency/build folders are skipped. Select a trusted, bounded project root.
- The program does not change source files, boards or shared memory. Context may include matching, non-superseded decision hints from a clean matching revision. Existing memory writes, coordination, advanced engine support and administration remain in the original application.
