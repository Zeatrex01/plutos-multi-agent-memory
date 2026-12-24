# Contributing

Thank you for looking. Plutos is small on purpose; a change is welcome when it serves any project someone works
on with AI tools, not one field's needs.

- **Before a change:** open an issue that says what is wrong or missing and how you would check it is fixed.
  A bug report with the steps to reproduce it is the most useful one.
- **The change:** one change per pull request, the smallest that does it, with a test that fails without it. No
  new dependency without a reason in the issue.
- **The program** (`lite/`): `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
  `cargo test --locked` must pass there.
- **The 0.6 app** (branch `plut-os-0.6`, needs Node.js 22): bug fixes only, as a pull request into that branch.
  `npm install`, then `npm test`.
- **Licence:** contributions are accepted under the Apache License 2.0 (section 5 of `LICENSE`).

# Releasing

Set the version in `lite/Cargo.toml` (and `Cargo.lock`), `lite/install.sh`, `lite/install.ps1` and
`plugins/plutos-setup/.claude-plugin/plugin.json`; the tests check that they agree. Publish a GitHub release with
the tag `v<version>`; `release.yml` builds, tests and attaches the packages.
