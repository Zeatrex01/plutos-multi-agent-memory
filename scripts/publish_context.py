"""Manually publish one reviewed portable Context ZIP to a local signed channel."""
import argparse
import json
from pathlib import Path
import tempfile
from zipfile import ZipFile

from update_plugins import FILES, PLUGIN, TAG, digest, feed_url, run


def publish(archive, expected, feed, key):
    from io import BytesIO

    origin = feed_url(feed)
    data = archive.read_bytes()
    if digest(data) != expected.lower():
        raise ValueError("Package digest mismatch")
    names = ["plugin.json", *("skills/plutos-recall/" + name for name in FILES)]
    with ZipFile(BytesIO(data)) as package, tempfile.TemporaryDirectory() as tmp:
        if sorted(package.namelist()) != sorted(names):
            raise ValueError("Unexpected package files")
        for name in names:
            if package.getinfo(name).file_size > 65536:
                raise ValueError("Oversize component")
            dest = Path(tmp, PLUGIN, name)
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(package.read(name))
        manifest = json.loads(package.read("plugin.json"))
        tag = "context-v" + manifest["version"]
        if manifest["name"] != "plutos-context" or not TAG.fullmatch(tag):
            raise ValueError("Unexpected plugin or version")

        def git(*args):
            return run(tmp, "git", "-c", "core.autocrlf=false", "-c", "user.name=Plutos",
                       "-c", "user.email=publisher@localhost", *args)

        git("init", "--quiet")
        git("add", "--", PLUGIN)
        git("commit", "-qm", tag)
        git("-c", "gpg.format=ssh", "-c", "user.signingkey=" + str(key.resolve(strict=True)),
            "tag", "-s", "-m", tag, tag)
        git("push", "--quiet", origin, "refs/tags/" + tag)
        return tag


if __name__ == "__main__":
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("archive", type=Path)
    cli.add_argument("--sha256", required=True)
    cli.add_argument("--feed", required=True, type=Path)
    cli.add_argument("--signing-key", required=True, type=Path)
    args = cli.parse_args()
    print(publish(args.archive, args.sha256, args.feed, args.signing_key))
