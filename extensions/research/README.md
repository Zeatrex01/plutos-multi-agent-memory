# Research 0.4.2

Keep the installed Plutos core. This is a separate Rust CLI and stdio MCP server.
Tested with the installed 1.3.0 CLI. No core rebuild, background service, account or search key.
Run from a trusted project root. Keep .plutos/research out of version control.

- Linux: set PLUTOS_CONTEXT_BIN to the absolute trusted plutos executable or installed launcher.
- Windows: set $env:PLUTOS_CONTEXT_BIN to the absolute installed plutos.exe path.
- Run plutos-research mcp ROOT --online or pipe a JSON object into plutos-research call ROOT research_investigate --online.
- Start with {"query":"approved project decisions"}. Query alone never makes an HTTP request.
- For a public gap use e.g. {"query":"SQLite FTS5 bm25","seeds":["https://www.sqlite.org/fts5.html"],"required":["bm25("],"limit":1}.
- Without --online only research_recall, research_read and research_compare are exposed. Without the binding, projectContext.status is unbound. An unavailable or incomplete check does not establish absence.
- With the binding, investigate reads recall and linked local cards using --root. A whole multiword decision phrase can pause general discovery for verification. Explicit seeds, literals, catalog requests or fresh checks take priority. Inspect the projectContext separately from public evidence. Check live decisions through the authorized host. No Drive polling.
- Only approved publicQuery terms, catalog parameters and seed URLs can initiate online discovery. No credentials or signed URLs. Scope links by origin unless explicitly authorized. Defaults are five pages and two links, with maxPages 1..8 and maxDepth 0..4. Robots and redirects cost additional requests. Keep the existing 35 second collection loop budget. Individual requests can finish later.
- Extract and rank before retaining at most 1,000,000 UTF-8 bytes of each snapshot. The HTTP reader is bounded to 4 MiB. Check truncated and documentOffset (Unicode scalars into extracted text). Read offsets are relative to the retained snapshot. Use required for literal constraints. A code name like allow_redirects is matched intact by default. An explicit required list overrides inferred literals.
- A snapshot is evidence, never an approved decision. Verify scope, source, date, license and conflicts. Only queue a short validated rule via the existing capture review workflow if already enabled and authorized. Never auto-approve.
- Disconnect by removing the host binding or launcher. Preserve the project snapshots and core installation.

## Try without changing your agent

Build with `cargo build --locked --release --manifest-path native/Cargo.toml` or unpack the binary for your OS in a trusted directory. Put that directory on PATH for this shell. The Windows executable uses Windows TLS. Linux uses the system TLS libraries. Run from a disposable project first.

Linux shell

```sh
export PLUTOS_CONTEXT_BIN="$(command -v plutos)"
printf '%s' '{"query":"approved project decisions"}' | plutos-research call . research_investigate --online
```

Windows PowerShell

```powershell
$env:PLUTOS_CONTEXT_BIN = (Get-Command plutos.exe -CommandType Application).Source
'{"query":"approved project decisions"}' | plutos-research.exe call . research_investigate --online
```

For a read-only offline server configure the client's command as the absolute binary path and arguments as `["mcp","/absolute/project"]`. Use the matching absolute Windows project directory on Windows. Add `--online` only for approved research. Restart the client after configuration. Do not put personal paths in shared configuration. Install the bundled plutos-research skill only in clients that support skills.

The optional repository helper requires Python and Git. Run `python repo_evidence.py --help` before use. It reads a local checkout. It is independent of the native executable.

## Validation from the repository

Run `cargo test --locked --manifest-path native/Cargo.toml`. Set RESEARCH_BIN to the absolute built executable and run `python -m unittest discover` in this directory. For the real project test, set PLUTOS_TEST_CORE to an absolute installed Plutos 1.3.0 executable as well.

To package a release, run `python package_release.py linux /absolute/path/to/plutos-research linux.zip` after building. Use `windows` and the corresponding .exe for Windows x64. Use a fresh output path. Cargo must have the target dependencies cached to generate offline license notices. Unpack in a clean directory and verify SHA256SUMS before enabling the server.
