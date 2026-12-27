"""Change the 96-question fixture, then withhold its answer records. No real project is used."""
import argparse
from collections import Counter
import json
from pathlib import Path
import random
import re
import tempfile

from questions import ask, groups, prepare

FIXTURE = Path(__file__).with_name("holdout.txt")


def mutate(text, replacements, rng):
    def number(match):
        if "." in match[0]:
            return f"{rng.randrange(8, 22):02d}.{rng.randrange(0, 59):02d}"
        return str(int(match[0]) + rng.randint(1, 19))

    text = re.sub(r"\b\d{1,2}\.\d\d\b|\d+", number, text)
    for old, new in replacements.items():
        text = re.sub(old, new, text, flags=re.I)
    return text


def trial(binary, vocabulary, generation, result):
    rng = random.Random(916265 + generation)
    names = ["Vega", "Badem", "Alaca", "Elm", "Spruce", "Zinnia"]
    rng.shuffle(names)
    labels = dict(zip(("Pazar Feneri", "Sarnıç", "Ekin", "Switchback", "Juniper", "Lantern"), names))
    replacements = {**labels, "kehribar": "turuncu", "güncel": "geçerli",
                    "GPX": "CSV", "four-second": "six-second", "bottom left": "upper right"}
    for label, records, cases in groups(FIXTURE):
        words = vocabulary if label.startswith("Turkish") else None
        rows, remap = [], {}
        for i, row in enumerate(records):
            rid = f"n{rng.randrange(10**7, 10**9)}"
            text = mutate(row["text"], replacements, rng)
            if text == row["text"] or rid in remap.values():
                raise ValueError(f"Could not perturb record {i} of {label}")
            remap[row["id"]] = rid
            kind = "decision" if (generation + i) % 2 else "claim"
            rows.append(dict(id=rid, text=text, kind=kind))
        rng.shuffle(rows)
        with tempfile.TemporaryDirectory(prefix="plutos-counterfacts-") as tmp:
            full = prepare(Path(tmp) / "all", rows, words)
            reduced = {rid: prepare(Path(tmp) / rid, [r for r in rows if r["id"] != rid], words)
                       for rid in remap.values()}
            for i, (question, expected) in enumerate(cases):
                prompt = mutate(question, labels, rng)
                want = [remap[k] for k in expected]
                runs = [("control", full, [])]
                if want:
                    runs = [("present", full, want), ("removed", reduced[want[0]], [])]
                for mode, scope, goal in runs:
                    got, _ = ask(binary, *scope, f"reader-{i}", prompt)
                    result[mode]["cases"] += 1
                    result[mode]["exact"] += int(got == goal)
                    result[mode]["unexpected"] += int(bool(got) and got != goal)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--words", type=Path, required=True)
    parser.add_argument("--repeat", type=int, default=4)
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    scores = {k: Counter() for k in ("present", "removed", "control")}
    for n in range(args.repeat):
        trial(args.binary.resolve(strict=True), args.words.resolve(strict=True), n, scores)
    print(json.dumps(scores, indent=2))
