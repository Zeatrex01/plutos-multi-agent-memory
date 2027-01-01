"""Opt-in, signed updates for standalone Plutos Context skills. See docs/plugin-updates.md."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import time

ORIGIN = "https://github.com/Zeatrex01/plutos-multi-agent-memory.git"
PLUGIN = "plugins/plutos-context/"
FILES = ("SKILL.md", "agents/openai.yaml", "scripts/select_threads.py")
TAG = re.compile(r"context-v((?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*)\.(?:0|[1-9][0-9]*))")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def run(cwd, *args, data=b""):
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_TERMINAL_PROMPT="0", GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL=os.devnull)
    return subprocess.run(args, input=data, cwd=cwd, env=env, check=True,
                          stdout=subprocess.PIPE, timeout=60).stdout


def feed_url(feed):
    if feed is None:
        return ORIGIN
    if not feed.is_absolute():
        raise ValueError("Expected an absolute local feed path")
    repo = feed.resolve(strict=True)
    if not repo.as_uri().startswith("file:///"):
        raise ValueError("Use a local feed, not a network share")
    if not repo.is_dir() or run(repo, "git", "--git-dir=.", "rev-parse",
                                "--is-bare-repository").strip() != b"true":
        raise ValueError("Expected a bare Git feed")
    return repo.as_uri()


def candidate(key, previous, origin):
    # Use a disposable bare repo. Never check out or execute downloaded content.
    with tempfile.TemporaryDirectory() as tmp:
        def git(*args):
            return run(tmp, "git", *args)

        git("init", "--bare", "--quiet")
        refs = git("ls-remote", "--refs", "--tags", origin, "refs/tags/context-v*")
        tags = [line.split()[1].removeprefix("refs/tags/") for line in refs.decode().splitlines()]
        versions = {tuple(map(int, m[1].split("."))): tag for tag in tags if (m := TAG.fullmatch(tag))}
        if not versions:
            raise ValueError("No stable Context tag")
        version = max(versions)
        tag = versions[version]
        if previous and version < tuple(previous["version"]):
            raise ValueError("Refusing downgrade")
        git("fetch", "--quiet", "--depth=1", "--no-tags", origin, "refs/tags/" + tag)
        raw = git("cat-file", "tag", "FETCH_HEAD")
        marker = b"-----BEGIN SSH SIGNATURE-----"
        body, sep, signature = raw.partition(marker)
        if not sep or b"tag " + tag.encode() not in body.split(b"\n\n", 1)[0].splitlines():
            raise ValueError("Expected signed annotated tag with matching name")
        Path(tmp, "signers").write_bytes(b"plutos " + key + b"\n")
        Path(tmp, "signature").write_bytes(marker + signature)
        run(tmp, "ssh-keygen", "-Y", "verify", "-n", "git", "-I", "plutos",
            "-f", "signers", "-s", "signature", data=body)
        if previous and version == tuple(previous["version"]):
            if previous["tag_hash"] != digest(raw):
                raise ValueError("Refusing replaced tag")
            return None
        prefix = "FETCH_HEAD^{}:" + PLUGIN
        manifest = json.loads(git("cat-file", "blob", prefix + "plugin.json"))
        if manifest["name"] != "plutos-context" or manifest["version"] != tag.removeprefix("context-v"):
            raise ValueError("Tag and manifest disagree")
        files = {}
        for name in FILES:
            path = prefix + "skills/plutos-recall/" + name
            if int(git("cat-file", "-s", path)) > 65536:
                raise ValueError("File exceeds 64 KiB")
            files[name] = git("cat-file", "blob", path).decode()
        if not files["SKILL.md"].startswith("---\nname: plutos-recall\n"):
            raise ValueError("Wrong skill")
        return dict(version=version, tag_hash=digest(raw), files=files, key=digest(key))


def read_install(folder):
    state = folder / ".plutos-update.json"
    if folder.is_symlink() or getattr(folder, "is_junction", lambda: False)() or state.is_symlink():
        raise ValueError("Refusing symlink")
    old = json.loads(state.read_bytes())
    expected = set(FILES) | {state.name, "scripts", "agents"}
    paths = list(folder.rglob("*"))
    if (any(p.is_symlink() or getattr(p, "is_junction", lambda: False)() for p in paths)
            or {p.relative_to(folder).as_posix() for p in paths} != expected
            or any((folder / n).read_bytes() != old["files"][n].encode() for n in FILES)):
        raise ValueError("Local edits, refusing to overwrite")
    return old


def activate(folder, old, new):
    # Never remove the previous version unless the new tree has been activated.
    folder.parent.mkdir(parents=True, exist_ok=True)
    previous = folder.with_name(".plutos-recall.previous")
    with tempfile.TemporaryDirectory(dir=folder.parent) as tmp:
        staged = Path(tmp) / "new"
        for name in FILES:
            path = staged / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(new["files"][name].encode())
        (staged / ".plutos-update.json").write_bytes(json.dumps(new).encode())
        if previous.exists() or previous.is_symlink():
            raise ValueError("Inspect .plutos-recall.previous before continuing")
        if old:
            if read_install(folder) != old:
                raise ValueError("Install changed during check")
            folder.rename(previous)
        try:
            staged.rename(folder)
        except OSError:
            if old:
                previous.rename(folder)
            raise
        if old:
            shutil.rmtree(previous)


def manage(action, root, keyfile=None, feed=None, check_now=False):
    folder = root / "plutos-recall"
    if action == "install":
        if folder.exists() or folder.is_symlink():
            raise ValueError("Existing install, refusing to overwrite")
        old = None
    else:
        old = read_install(folder)
    if action == "rollback":
        if not old.get("backup"):
            raise ValueError("No previous skill")
        new = dict(old, files=old["backup"], backup=None)
    else:
        kind, pub, *_ = keyfile.read_bytes().split()
        if kind != b"ssh-ed25519":
            raise ValueError("Expected Ed25519 public key")
        key = kind + b" " + pub
        if old and old["key"] != digest(key):
            raise ValueError("Signing key changed")
        origin = feed_url(feed)
        if old and old.get("feed", ORIGIN) != origin:
            raise ValueError("Update feed changed")
        if old and not check_now and 0 <= time.time() - old["checked"] < 86400:
            return "Already checked"
        new = candidate(key, old, origin)
        if new is None:
            if read_install(folder) != old:
                raise ValueError("Install changed during check")
            with tempfile.TemporaryDirectory(dir=root) as tmp:
                stamp = Path(tmp) / "checked"
                stamp.write_bytes(json.dumps(dict(old, checked=time.time())).encode())
                stamp.replace(folder / ".plutos-update.json")
            return "Current"
        new.update(feed=origin, checked=time.time(), backup=old["files"] if old else None)
    activate(folder, old, new)
    return "Rolled back" if action == "rollback" else "Installed " + ".".join(map(str, new["version"]))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("install", "update", "rollback"))
    parser.add_argument("--skills", required=True, type=Path)
    parser.add_argument("--key", type=Path)
    parser.add_argument("--feed", type=Path, help="Absolute local bare Git repository, pinned on install")
    parser.add_argument("--check-now", action="store_true", help="Skip only the daily interval for this check")
    args = parser.parse_args()
    if args.action != "rollback" and not args.key:
        parser.error("--key is required")
    try:
        print(manage(args.action, args.skills.expanduser(), args.key, args.feed, args.check_now))
    except (ValueError, KeyError, OSError, subprocess.SubprocessError) as exc:
        raise SystemExit(str(exc)) from exc
