# Optional Context updates

Use the host's own marketplace updates for native plugins, including Claude Code.
Do not install a second copy. This optional updater manages **one standalone
plutos-recall skill** including its Python helper and OpenAI metadata. It never
touches project memory, account settings, Plutos Core or Research. It adds no
dependencies to the Rust binary.

## Trust and availability

The stable channel starts with a maintainer-signed annotated Git tag named
`context-vX.Y.Z` matching the Context manifest. Existing extension bundle tags
do not enable this channel. Until a signed Context tag and independently
verified Ed25519 public key are available, use a reviewed manual install.
The updater fails closed. A trusted signer can change agent instructions and
helper code. Use a protected directory outside any working project for both
the reviewed updater and the verified public key. Do not schedule a script
from a mutable checkout. Require Python 3.12+, Git and OpenSSH with
`ssh-keygen -Y verify`. Run as your normal user.

## Opt in

Copy `scripts/update_plugins.py` and the verified public key to the paths below.
Choose an empty destination for `plutos-recall` under the host's skills directory.
For Antigravity substitute its configured skills directory, typically
`~/.gemini/config/skills`, in both commands.

```sh
python3 "$HOME/.local/lib/plutos/update_plugins.py" install --skills "$HOME/.agents/skills" --key "$HOME/.local/lib/plutos/context.pub"
```

### Private feed

The default feed is the public Plutos Git repository. For a private channel, add
`--feed "/absolute/path/to/context.git"` on **both** install and update.
For example, on Windows use `--feed "C:\PlutosTools\context.git"`. This must be
a local bare Git repository maintained by the trusted publisher. No remote is
needed. The updater reads signed Context tags from this repository only. It
does not create tags, transfer releases to the repository or use a public fallback.
Protect the feed and updater against other writers. Keep the signing key outside
the installation and feed. Only the verified public key belongs with the updater.

A publisher can create an empty feed with `git init --bare PATH` and transfer
an approved signed release with `git push PATH refs/tags/context-vX.Y.Z`.
Review the published commit first. A tag push includes the reachable history.
Use a dedicated distribution repository if source history must stay private.
The tag's commit must include `plugins/plutos-context/plugin.json` and the
three managed files in `plugins/plutos-context/skills/plutos-recall/`.

The canonical feed location and public key fingerprint are pinned on install.
Changing either requires a fresh reviewed installation. Rollback stays offline.

### Publish a reviewed portable ZIP

The optional publisher signs only the manifest and three expected skill files in a fresh, isolated commit. Check the ZIP against an independently reviewed SHA-256 digest. Keep the dedicated signing key out of the feed, the managed skills tree and scheduled task arguments. Protect it with user-only permissions. A local signer and consumer on one machine cannot defend against compromise of the same user account.

```sh
python3 scripts/publish_context.py Context-1.2.3.zip --sha256 REVIEWED_DIGEST --feed /absolute/context.git --signing-key /protected/context
```

This command requires an existing bare repository and an Ed25519 SSH signing key. Never schedule the publisher or silently sign incoming files. Only the update command runs on a schedule. It reads a pinned local feed without contacting a public service. A new upstream release has no effect until a reviewed package is signed and deposited here. The optional `--check-now` flag skips the 24-hour interval only. Signature, origin, version and local modification checks still apply. Use it for an explicit verification or a schedule already limited to once daily. Restart the client after skill changes.

### Scheduling

For automatic checks, add this line to your user crontab on Linux. Adjust PATH
if needed. Only successful checks count toward the 24-hour interval.

```cron
17 */6 * * * python3 "$HOME/.local/lib/plutos/update_plugins.py" update --skills "$HOME/.agents/skills" --key "$HOME/.local/lib/plutos/context.pub"
```

On Windows, use Task Scheduler with a daily user task and the full path to
`python.exe`. Use the arguments below after replacing USER with your profile
name. Choose **Do not start a new instance**.

```text
"C:\Users\USER\PlutosTools\update_plugins.py" update --skills "C:\Users\USER\.agents\skills" --key "C:\Users\USER\PlutosTools\context.pub"
```

Only one writer should manage each destination. Remove the scheduled task to
stop checks. No daemon, automatic registration or startup network request is
installed. A check fetches Git data from the selected feed into a temporary bare repository.
No conversation or workspace records are uploaded. The signature, tag name
and manifest must agree. A downgrade, replaced tag, signing key change or
local file edit stops the update. The updater stages all three files before
swapping directories. The two renames leave a brief gap. On activation error
it restores the prior directory. After an abrupt interruption, stop the
schedule and inspect `.plutos-recall.previous` in the skills directory before
resuming. Restore it by renaming it to `plutos-recall` if that folder is absent.

For a one-step offline rollback, run the updater with `rollback --skills PATH`.
It keeps the highest accepted version so the same release stays skipped until
a newer signed tag appears. Restart the agent to reload the skill.

Run `python3 -B scripts/test_update_plugins.py` for disposable offline fixtures.
