"""Replay the synthetic 1.3.2 linked-document comparison with local CLI builds.

Python 3.10+. Run from any directory with paths to one or more trusted binaries.
Each request gets a temporary project and cache. No agent or network is needed.
"""
import argparse
from collections import Counter
import json
import os
from pathlib import Path
import subprocess
import tempfile

HERE = Path(__file__).resolve().parent
WORDS = HERE.parents[1] / "lite/words/tr.txt"


def evaluate(binary, card, case):
    with tempfile.TemporaryDirectory() as scratch:
        base = Path(scratch).resolve()
        root = base / "project"
        root.mkdir()
        env = dict(os.environ, PLUTOS_CACHE=str(base / "cache"), PLUTOS_WORDS=str(WORDS))

        def run(*args, event=None):
            output = subprocess.run(
                [binary, *args], cwd=root, env=env, encoding="utf-8", check=True,
                input=json.dumps(event) if event else None, stdout=subprocess.PIPE, timeout=30,
            ).stdout
            return json.loads(output) if output.strip() else {}

        run("init", ".")
        project = run("session-start", "--root", ".")["projectId"]

        def scoped(*args):
            return run("--project-id", project, *args)

        if case["decision"]:
            scoped("remember", "--new", case["decision"])
        source = base / "card.md"
        source.write_text(card, encoding="utf-8")
        if scoped("brain", "link", str(source))["linked"] != 1:
            raise ValueError("Failed to link the test document")
        prompt = case["prompt"]
        event = dict(hook_event_name="UserPromptSubmit", cwd=str(root),
                     projectId=project, prompt=prompt, session_id="fixture")
        response = run("hook", "--root", str(root), "--agent", "codex", event=event)
        text = response.get("hookSpecificOutput", {}).get("additionalContext", "")
        hook = json.loads(text[text.index("{"):]) if "{" in text else {}
        context = scoped("context", ".", prompt)
        for route, result in (("hook", hook), ("context", context)):
            hint = next((v for v in result.get("memoryHints", []) if v["kind"] == "brain"), None)
            pointer = result.get("brainReference")
            hit = pointer or hint
            if hit and (hit["file"] != source.name or not 1 <= hit["line"] <= len(card.splitlines())):
                raise ValueError("Invalid source location")
            if pointer:
                if hint or "text" in pointer:
                    raise ValueError("Unexpected source content alongside a reference")
                rows = scoped("brain", "search", pointer["topic"])["matches"]
                if not any(r["file"] == source.name and r["line"] == hit["line"] for r in rows):
                    raise ValueError("Could not reopen reference in the bound project")
            yield route, hit["line"] if hit else 0, bool(pointer)


def score(binary):
    totals = {}
    for language in ("en", "tr"):
        path = HERE / "linked" / (language + ".json")
        data = json.loads(path.read_text(encoding="utf-8"))
        lines = data["card"].splitlines()
        if len(data["cases"]) != 40 or sum(c["line"] == 0 for c in data["cases"]) != 20:
            raise ValueError("Expected 20 labeled requests and 20 controls per language")
        for case in data["cases"]:
            expected = case["line"]
            if expected and not (1 <= expected <= len(lines) and lines[expected - 1].strip()
                                 and not lines[expected - 1].startswith("#")):
                raise ValueError("Expected a document body line")
            for route, found, pointer in evaluate(binary, data["card"], case):
                counts = totals.setdefault(route, {}).setdefault(language, Counter(
                    exact=0, wrong=0, silent=0, false_leads=0, quiet_controls=0, reopened=0))
                if expected:
                    key = "exact" if expected == found else "wrong" if found else "silent"
                else:
                    key = "false_leads" if found else "quiet_controls"
                counts[key] += 1
                counts["reopened"] += int(pointer)
    return totals


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binaries", nargs="+", type=Path)
    args = parser.parse_args()
    print(json.dumps([score(binary.resolve(strict=True)) for binary in args.binaries], indent=2))
