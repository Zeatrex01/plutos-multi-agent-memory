# Security

Plutos runs on your computer only. The program makes no network requests, runs no project code and starts one
other program, `git status`. Its MCP server talks over stdio and reads one folder. The installers download from
this repository's releases and check the SHA-256 sum published with them. The earlier 0.6 app (branch
`plut-os-0.6`) has a dashboard that listens on 127.0.0.1 only.

To report a security problem, use GitHub's private vulnerability reporting ("Report a vulnerability" on this
repository's Security tab). Please do not open a public issue for it. Say what you saw, the version
(`plutos --version`), the operating system and the steps to reproduce it.

Fixes go into the newest 1.x release.
