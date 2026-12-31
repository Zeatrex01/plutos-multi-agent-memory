"""Package a local release build without traversing any project data directories."""
import argparse
import hashlib
import json
from pathlib import Path
import subprocess
import zipfile


HERE = Path(__file__).resolve().parent
TARGETS = {"linux": "x86_64-unknown-linux-gnu", "windows": "x86_64-pc-windows-gnu"}


def notices(target):
    packages = json.loads(subprocess.check_output([
        "cargo", "metadata", "--format-version", "1", "--locked", "--offline",
        "--manifest-path", str(HERE / "native/Cargo.toml"), "--filter-platform", target
    ]))["packages"]
    index, bodies = [], {}
    for pkg in sorted(packages, key=lambda p: (p["name"], p["version"])):
        if pkg["name"] == "plutos-research":
            continue
        name, version = pkg["name"], pkg["version"]
        folder = Path(pkg["manifest_path"]).parent
        docs = sorted(f for f in folder.iterdir() if f.is_file()
                      and f.name.lower().startswith(("license", "copying", "notice")))
        if not docs and name == "selectors" and pkg["license"] == "MPL-2.0":
            docs = [HERE / "MPL-2.0.txt"]
        if not docs or not pkg["license"]:
            raise ValueError(f"Check license for {name} {version}")
        index.append(f'{name} {version} | {pkg["license"]} | https://crates.io/crates/{name}/{version}')
        for f in docs:
            bodies.setdefault(f.read_text(errors="replace"), []).append(f"{name} {version} {f.name}")
    return ("\n".join(index) + "\n\n" +
            "\n\n".join("\n".join(names) + "\n" + body for body, names in bodies.items())).encode()


def package(platform, binary, out):
    filename = "plutos-research" + (".exe" if platform == "windows" else "")
    data = binary.read_bytes()
    magic = b"MZ" if platform == "windows" else b"\x7fELF"
    if not data.startswith(magic):
        raise ValueError("Check executable platform")
    files = {filename: data, "LICENSE": (HERE.parents[1] / "LICENSE").read_bytes(),
             "NOTICE": (HERE / "NOTICE").read_bytes(),
             "THIRD-PARTY.txt": notices(TARGETS[platform])}
    for path in ("README.md", "skills/plutos-research/SKILL.md", "repo_evidence.py"):
        files[path] = (HERE / path).read_bytes()
    files["SHA256SUMS"] = "".join(
        f"{hashlib.sha256(files[k]).hexdigest()}  {k}\n" for k in sorted(files)).encode()
    with zipfile.ZipFile(out, "x", zipfile.ZIP_DEFLATED, compresslevel=9) as archive:
        for path, value in sorted(files.items()):
            info = zipfile.ZipInfo(path)
            info.create_system = 3
            info.external_attr = (0o100755 if path == filename else 0o100644) << 16
            archive.writestr(info, value, compress_type=zipfile.ZIP_DEFLATED)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("platform", choices=TARGETS)
    parser.add_argument("binary", type=Path)
    parser.add_argument("out", type=Path)
    package(**vars(parser.parse_args()))
