"""Build the portable Context plugin and its Claude Code variant in a new directory."""
import argparse
import hashlib
import json
from pathlib import Path
import re
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

SOURCE = Path(__file__).resolve().parents[1] / "plugins/plutos-context"
SKILL_FILES = [
    "skills/plutos-recall/SKILL.md",
    "skills/plutos-recall/agents/openai.yaml",
    "skills/plutos-recall/scripts/select_threads.py",
]
MANIFESTS = {"": "plugin.json", "-claude": ".claude-plugin/plugin.json"}


def build(out, source=SOURCE):
    # Never walk a checkout or include private host configuration.
    files = {}
    for name in [*SKILL_FILES, *MANIFESTS.values(), "README.md"]:
        path = source / name
        if path.resolve() != source.resolve() / name:
            raise ValueError(f"unexpected link in {name}")
        files[name] = path.read_text(encoding="utf-8").encode("utf-8")
    version = json.loads(files["plugin.json"])["version"]
    if not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version):
        raise ValueError("expected a stable Context version")
    for name in MANIFESTS.values():
        manifest = json.loads(files[name])
        if manifest["name"] != "plutos-context" or manifest["version"] != version:
            raise ValueError(f"inconsistent Context manifest: {name}")

    out.mkdir(parents=True, exist_ok=False)
    sums = []
    for suffix, manifest in MANIFESTS.items():
        archive = out / f"Context-{version}{suffix}.zip"
        with ZipFile(archive, "x") as bundle:
            extras = ["README.md"] if suffix == "-claude" else []
            for name in [manifest, *SKILL_FILES, *extras]:
                entry = ZipInfo(name)  # Fixed epoch, independent of checkout time.
                entry.create_system = 3
                entry.external_attr = 0o100644 << 16
                bundle.writestr(entry, files[name], compress_type=ZIP_DEFLATED)
        sums.append(f"{hashlib.sha256(archive.read_bytes()).hexdigest()}  {archive.name}\n")
    (out / "SHA256SUMS").write_bytes("".join(sums).encode("ascii"))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    build(parser.parse_args().output)
