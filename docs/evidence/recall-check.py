"""Replay Turkish hook cases on synthetic records. Python 3.10+, no model or network.

python recall-check.py /path/to/plutos [--words /path/to/words-tr.txt] [--speed]
Run each build with its matching vocabulary. Omit --words to disable extra vocabularies.
"""
import argparse
import json
import os
from pathlib import Path
import statistics
import subprocess
import tempfile
import time


def invoke(project, args, event=None):
    env = os.environ.copy()
    for key in ("CLAUDE_CODE_SESSION_ID", "PLUTOS_SESSION", "CODEX_THREAD_ID", "CODEX_SESSION_ID"):
        env.pop(key, None)
    env["PLUTOS_CACHE"] = str(project.parent / "cache")
    env["PLUTOS_WORDS"] = str(options.words.resolve()) if options.words else ""
    result = subprocess.run(
        [binary, *args], input=json.dumps(event) if event else None,
        cwd=project, env=env, encoding="utf-8", capture_output=True, check=True, timeout=120,
    )
    return json.loads(result.stdout or "{}")


def questions(project, blocks, controls):
    brain = project / ".plutos" / "brain"
    brain.mkdir(parents=True)
    (project / "package.json").write_text("{}")
    records = []
    cases = []
    for index, block in enumerate(blocks.strip().split("\n\n")):
        fact, *positive, negative = block.splitlines()
        row = {"id": f"case{index:02d}", "kind": "decision", "text": fact}
        (brain / (row["id"] + ".json")).write_text(json.dumps(row, ensure_ascii=False), encoding="utf-8")
        records.append(fact)
        cases.extend((q, index) for q in positive)
        controls.append(negative)
    totals = dict(positives=len(cases), top1=0, extra=0, controls=len(controls), false_hints=0)
    for i, (prompt, expected) in enumerate(cases + [(q, None) for q in controls]):
        event = dict(cwd=str(project), session_id=f"qa{i}", prompt=prompt, hook_event_name="UserPromptSubmit")
        data = invoke(project, ["hook"], event)
        text = data.get("hookSpecificOutput", {}).get("additionalContext", "")
        hits = sorted((text.index(fact), j) for j, fact in enumerate(records) if fact in text)
        if expected is None:
            totals["false_hints"] += bool(hits)
        else:
            totals["top1"] += bool(hits) and hits[0][1] == expected
            totals["extra"] += len(hits) > 1
        if options.verbose and [j for _, j in hits] != ([] if expected is None else [expected]):
            print(prompt, "expected", expected, "got", [j for _, j in hits])
    return totals


def speed(project, layout):
    # Keep these inputs identical between layouts. Measure fresh processes,
    # starting after fixture creation. The OS file cache is not flushed.
    rows = [dict(id=f"fixture{i:05d}", kind="decision",
                 text=f"Test calibration code token{i:04d} uses {4123+i} pixels.") for i in range(5000)]
    if layout == "packed":
        d = project / "docs" / "handoff"
        d.mkdir(parents=True)
        (d / "CONTEXT.json").write_text(json.dumps({"decisions": rows}), encoding="utf-8")
    else:
        d = project / ".plutos" / "brain"
        d.mkdir(parents=True)
        for row in rows:
            (d / (row["id"] + ".json")).write_text(json.dumps(row), encoding="utf-8")
    times = []
    for i in [0, *range(5, 5000, 100)]:
        start = time.perf_counter()
        result = invoke(project, ["recall", f"token{i:04d}"])
        times.append((time.perf_counter() - start) * 1000)
        if result["matches"][0]["id"] != rows[i]["id"]:
            raise ValueError(f"Wrong first hit for {i}")
    return dict(first_ms=round(times[0], 2), median_ms=round(statistics.median(times[1:]), 2),
                p95_ms=round(sorted(times[1:])[47], 2), top1=len(times)-1)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--words", type=Path)
    parser.add_argument("--speed", action="store_true")
    parser.add_argument("--verbose", action="store_true")
    options = parser.parse_args()
    binary = options.binary.resolve(strict=True)
    if options.words and not options.words.is_file():
        parser.error("Vocabulary file does not exist")
    cases = Path(__file__).with_name("recall-cases.txt").read_text(encoding="utf-8-sig")
    primary, rest = cases.split("# Suite A\n", 1)[1].split("# Unrelated controls\n")
    controls, secondary = rest.split("# Suite B\n")
    report = {}
    secondary, qualifiers = secondary.split("# Suite C\n")
    for name, blocks, negatives in [
        ("a", primary, controls.strip().splitlines()), ("b", secondary, []), ("c", qualifiers, [])
    ]:
        with tempfile.TemporaryDirectory(prefix="recall-test-") as tmp:
            report[name] = questions(Path(tmp) / "project", blocks, negatives)
    if options.speed:
        for layout in ("packed", "separate"):
            with tempfile.TemporaryDirectory(prefix="recall-test-") as tmp:
                report[layout] = speed(Path(tmp) / "project", layout)
    print(json.dumps(report))
