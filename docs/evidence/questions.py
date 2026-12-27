"""Replay automatic recall with a fresh process and reader per question.

Python 3.10+ and a local Plutos binary. No accounts, models or network.
Example: python docs/evidence/questions.py PLUTOS --words lite/words/tr.txt
Optionally add --before OLD --before-words OLD_TR --repeat 4. Each pair uses
the same prompt. Alternate the order, with separate projects and indexes.
Omitting a vocabulary disables it. --verbose prints non-exact answers.
Use --cases PATH for a text fixture with new subjects. Each section is an
independent project. Start a section with '# Turkish ...' to use --words.
Each block starts with a fact, followed by questions. Prefix a control with
'- ' and separate blocks with a blank line.
Scores count distinct cases once. Timings include process startup, not setup.
"""
import argparse
import json
import os
import random
from pathlib import Path
from statistics import median
import subprocess
import tempfile
from time import perf_counter_ns


def groups(cases_file=None):
    path = cases_file or Path(__file__).with_name("questions.txt")
    data = path.read_text(encoding="utf-8-sig")
    for section in data.split("# ")[1:]:
        title, body = section.strip().split("\n", 1)
        rows, cases = [], []
        for block in body.split("\n\n"):
            fact, *questions = block.splitlines()
            key = f"note{len(rows)}"
            rows.append(dict(id=key, kind="decision", text=fact))
            for q in questions:
                cases.append((q.removeprefix("- "), [] if q.startswith("- ") else [key]))
        if cases_file is None and title.startswith("Calendar"):
            # Same dense fixture as the handoff test. Both topic words are common.
            days = "Monday Tuesday Wednesday Thursday Friday".split()
            for i in range(10000):
                if i == 3187:
                    continue
                if i == 7218:
                    text = "The support rotation starts on Tuesday."
                elif i % 2:
                    text = f"The launch day for project {i} is {days[i % 5]}."
                else:
                    text = f"The Atlas review day for milestone {i} is {days[i % 5]}."
                rows.append(dict(id=f"item-{i}", kind="decision", text=text))
            rows.insert(3187, rows.pop(0))
        yield title, rows, cases

    if cases_file is not None:
        return

    # Same two common terms, with Turkish suffixes and both kinds of near-miss.
    rows = []
    for i in range(10000):
        text = (f"Kayıt {i} için yayın günü salı." if i % 2 else f"Bora inceleme günü {i} için cuma.")
        rows.append(dict(id=f"row{i}", kind="decision", text=text))
    rows[3187] = dict(id="selected", kind="decision", text="Bora yayın günü perşembe.")
    prompts = [
        "Bora yayın günü hangisi?", "Bora yayın günü neydi?", "Bora yayın gününü hatırlatır mısın?",
        "Bora'nın yayın tarihi neydi?", "bora hangi gun yayinlanacak", "Bora ne zaman yayına giriyor?",
        "Kaya yayın günü ne?", "Bora yayın ücreti nedir?", "Bora yayın saati kaç?", "Ne haber?",
    ]
    yield "Turkish scale", rows, [(q, ["selected"] if i < 6 else []) for i, q in enumerate(prompts)]

    # Clock fragments collide with plain numeric IDs in a token index.
    # Only station 19 has 21:45. The other 9,999 records all mention 19:30.
    rows = [dict(id="row0", kind="decision", text="Pine station 19 closing time is 21:45.")]
    rows.extend(dict(id=f"row{i}", kind="decision",
                     text=f"Pine station {i + 100} closing time is 19:30.")
                for i in range(1, 10000))
    yield "Numbered stations", rows, [
        ("What is the Pine station 19 closing time?", ["row0"]),
        ("At what time does Pine station 19 close?", ["row0"]),
        ("What is the closing time for Pine station 700?", ["row600"]),
        ("What is the closing time for Pine station 30?", []),
        ("What is the Pine station 45 closing time?", []),
        ("What is the Pine station 21 closing time?", []),
    ]


def prepare(folder, rows, words):
    project = folder / "project"
    location = project / "docs" / "handoff"
    location.mkdir(parents=True)
    (project / "package.json").write_text("{}", encoding="utf-8")
    (location / "CONTEXT.json").write_text(json.dumps({"decisions": rows}), encoding="utf-8")
    env = os.environ.copy()
    for name in ("PLUTOS_SESSION", "CODEX_SESSION_ID", "CODEX_THREAD_ID", "CLAUDE_CODE_SESSION_ID"):
        env.pop(name, None)
    env.update(PLUTOS_CACHE=str(folder / "cache"), PLUTOS_WORDS=str(words or ""))
    return project, env


def ask(binary, project, env, reader, prompt):
    event = dict(cwd=str(project), session_id=reader, hook_event_name="UserPromptSubmit", prompt=prompt)
    payload = json.dumps(event)
    start = perf_counter_ns()
    result = subprocess.run([binary, "hook"], cwd=project, env=env, input=payload,
                            encoding="utf-8", capture_output=True, check=True, timeout=120)
    ms = (perf_counter_ns() - start) / 1e6
    text = json.loads(result.stdout or "{}").get("hookSpecificOutput", {}).get("additionalContext", "")
    if not text:
        return [], ms
    data = json.loads(text[text.index("{"):])
    if data.get("memoryError"):
        raise RuntimeError(text)
    return [h["id"] for h in data["memoryHints"] if h["kind"] in ("decision", "claim")], ms


def timings(values):
    return dict(n=len(values), median_ms=round(median(values), 2),
                p95_ms=round(sorted(values)[(95 * len(values) - 1) // 100], 2))


def score(cases, answers, label, verbose):
    count = sum(bool(want) for _, want in cases)
    out = dict(questions=count, first=0, exact=0, wrong_first=0, extra=0,
               controls=len(cases) - count, false_hints=0)
    for (prompt, want), got in zip(cases, answers, strict=True):
        if want:
            out["first"] += got[:1] == want
            out["exact"] += got == want
            out["wrong_first"] += bool(got) and got[:1] != want
            out["extra"] += len(got) > 1
        else:
            out["false_hints"] += bool(got)
        if verbose and got != want:
            print(label, prompt, "wanted", want, "got", got)
    return out


def compare(options, title, folder, rows, cases):
    builds = {"current": (options.binary, options.words)}
    if options.before:
        builds = {"before": (options.before, options.before_words), **builds}
    runs, answers, times = {}, {}, {}
    for label, (binary, words) in builds.items():
        project, env = prepare(folder / label, rows, words if title.startswith("Turkish") else None)
        runs[label] = (binary, project, env)
        answers[label] = [None] * len(cases)
        times[label] = {"warm": [], "positive": [], "negative": []}
        ask(*runs[label], "warm", cases[0][0])
    order = list(range(len(cases)))
    rng = random.Random(26793)
    for trial in range(options.repeat):
        rng.shuffle(order)
        for index in order:
            prompt, want = cases[index]
            for label in (reversed(runs) if (trial + index) % 2 else runs):
                got, ms = ask(*runs[label], f"reader-{trial}-{index}", prompt)
                times[label]["warm"].append(ms)
                times[label]["positive" if want else "negative"].append(ms)
                if trial and got != answers[label][index]:
                    raise RuntimeError(f"Inconsistent answer for {prompt}")
                answers[label][index] = got
    report = {}
    for label in runs:
        summary = score(cases, answers[label], label, options.verbose)
        summary.update({key: timings(values) for key, values in times[label].items()})
        report[label] = summary
    return report


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("--words", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--before-words", type=Path)
    parser.add_argument("--repeat", type=int, default=1)
    selection = parser.add_mutually_exclusive_group()
    selection.add_argument("--scale-only", action="store_true")
    selection.add_argument("--cases", type=Path)
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()
    for key in ("binary", "words", "before", "before_words"):
        if path := getattr(args, key):
            setattr(args, key, path.resolve(strict=True))
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    if args.before_words and not args.before:
        parser.error("--before-words requires --before")
    results = {}
    for title, records, prompts in groups(args.cases):
        if title in results or not prompts:
            parser.error("Each section needs a distinct title and at least one question.")
        if args.scale_only and len(records) < 10000:
            continue
        with tempfile.TemporaryDirectory(prefix="plutos-questions-") as tmp:
            results[title] = compare(args, title, Path(tmp), records, prompts)
    if not results:
        parser.error("No question sections found.")
    print(json.dumps(results, indent=2))
