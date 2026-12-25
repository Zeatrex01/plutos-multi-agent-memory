#!/usr/bin/env python3
"""Checks the main notes of a brain. It reads files and changes nothing.

  check.py <folder>                check the main notes in <folder>
  check.py <folder> --old <brain>  the same, and compare with the notes as they are now
  check.py --room <file> ...       check decision notes from a room

REFUSED: fix the text before you write it (exit code 1).
LOOK:    a judgement; it may be fine.
"""
import re
import sys
from pathlib import Path

LIMITS = {"BRAIN.md": 7000, "CORE.md": 9000, "INDEX.md": 10500}  # characters; read in every job
LONG_LINE = 900  # characters, tables apart
LONG_FILE = 20000  # characters; read only when needed, so just a LOOK
FIELDS = ("id", "type", "title", "created", "updated", "status")
FOLDERS = ("projects", "engines", "ideas", "thoughts")
KINDS = "Decision|Lesson|Proposal|Promise|Kept|Fact"
DATE = re.compile(r"\b\d{4}-\d{2}-\d{2}\b")
WORDS = re.compile(r'(?<!\w)["“„«](?=\S)([^"“”„«»\n]{6,}?)(?<=\S)["”“»](?!\w)')

refused = 0


def refuse(name, text):
    global refused
    refused += 1
    print(f"REFUSED {name}: {text}")


def look(name, text):
    print(f"LOOK    {name}: {text}")


def read(path):
    return path.read_text(encoding="utf-8-sig").replace("\r\n", "\n")


def main_notes(root):
    files = sorted(root.glob("*.md"))
    for folder in FOLDERS:
        files += sorted((root / folder).glob("*.md"))
    return {p.relative_to(root).as_posix(): read(p) for p in files}


def body_of(text):
    """The text without front matter and code examples."""
    match = re.match(r"---\n.*?\n---\n", text, re.S)
    body = text[match.end():] if match else text
    body = re.sub(r"^```.*?^```", "", body, flags=re.S | re.M)
    return re.sub(r"^ {4,}(?![-*] |\d+\. ).*$", "", body, flags=re.M)


def check_form(name, text):
    front = re.match(r"---\n(.*?)\n---\n", text, re.S)
    if not front:
        refuse(name, "no front matter")
    else:
        for field in FIELDS:
            if not re.search(rf"^{field}: *\S", front[1], re.M):
                refuse(name, f"front matter lacks {field}")
    if "{{" in text:
        refuse(name, "a {{placeholder}} is left")
    if len(re.findall(r"^```", text, re.M)) % 2:
        refuse(name, "a code block is not closed")
    path, seen = [], set()
    for line in body_of(text).split("\n"):
        heading = re.match(r"(#{1,6}) +(.+)$", line)
        if heading:
            level = len(heading[1])
            if level > len(path) + 1:
                refuse(name, f"heading skips a level: {line[:70]}")
            path = (path + [""] * level)[: level - 1] + [heading[2].strip().lower()]
            if tuple(path) in seen:
                refuse(name, f"two headings alike: {line[:70]}")
            seen.add(tuple(path))
        elif len(line) > LONG_LINE and not line.startswith("|"):
            refuse(name, f"{len(line)} characters in one line: {line[:60]}")
    if name in LIMITS and len(text) > LIMITS[name]:
        refuse(name, f"{len(text)} characters, the limit is {LIMITS[name]}")
    elif name not in LIMITS and len(text) > LONG_FILE:
        look(name, f"{len(text)} characters: does every job need all of it?")


def check_decisions(name, text):
    """Every point under a "Decisions" heading has a date, and words or a reason."""
    for part in re.split(r"^(?=#{1,6} )", body_of(text), flags=re.M):
        if not re.match(r"#+ Decisions\s*$", part.split("\n")[0]):
            continue
        for point in re.split(r"^(?=[-*] )", part, flags=re.M)[1:]:
            if not DATE.search(point):
                refuse(name, f"decision without a date: {point[:70].strip()}")
            elif not WORDS.search(point) and "because" not in point:
                look(name, f"decision without their words or a reason: {point[:70].strip()}")


def check_brain(root, old):
    notes = main_notes(root)
    if "INDEX.md" not in notes:
        sys.exit(f"No INDEX.md in {root}: is this the brain folder?")
    known = {Path(n).stem for n in notes}
    places = [p for p in (root, old) if p]
    for place in places:
        known |= {p.parent.name for p in place.glob("skills/*/*")}
    index = notes["INDEX.md"]
    for name, text in notes.items():
        check_form(name, text)
        check_decisions(name, text)
        for link in sorted(set(re.findall(r"\[\[([^\]|#]+)", re.sub(r"`[^`\n]*`", "", body_of(text))))):
            if link not in known:
                refuse(name, f"[[{link}]] leads to no file")
        stem = Path(name).stem
        if "/" in name and f"[[{stem}]]" not in index and f"{stem}.md" not in index:
            refuse(name, "has no row in INDEX.md")
    for row in sorted(set(re.findall(r"^\|.*?`([\w./-]+\.\w+)`", index, re.M))):
        if not any((place / row).exists() for place in places):
            refuse("INDEX.md", f"the row {row} leads to no file")
    if old:
        before = main_notes(old)
        for name in sorted(before.keys() - notes.keys()):
            if any(any(place.glob(f"archive/{Path(name).stem}.*")) for place in places):
                print(f"GONE    {name}: archived")
            else:
                refuse(name, "is gone; put it in archive/ first, a note is never dropped")
        everything = "\n".join(notes.values())
        for name, text in before.items():
            for words in WORDS.findall(body_of(text)):
                if words not in everything:
                    look(name, f'their words leave the main notes, right only if replaced: "{words[:70]}"')
        for name in notes:
            if notes[name] != before.get(name):
                print(f"CHANGED {name}")
    return len(notes)


def check_room(path):
    name, text = path.name, body_of(read(path))
    if not re.fullmatch(r"decisions-\d{4}-\d{2}-\d{2}-[a-z0-9-]+-[a-z0-9]{6}\.md", name):
        refuse(name, "the name is not decisions-<YYYY-MM-DD>-<project>-<six characters>.md")
    parts = re.split(r"^## (.+)$", text, flags=re.M)
    if len(parts) < 3:
        refuse(name, "no note with a ## heading")
    for title, note in zip(parts[1::2], parts[2::2]):
        if not re.match(r".+ · \d{4}-\d{2}-\d{2} · .+", title):
            refuse(name, f'heading is not "<project> · <YYYY-MM-DD> · <title>": {title[:70]}')
        kind = re.search(rf"^({KINDS}): *\S", note, re.M)
        if not kind:
            refuse(name, f"no line that starts with {KINDS.replace('|', ':, ')}: under {title[:60]}")
        elif kind[1] == "Decision":
            for field in ("Why", "Words", "Replaces"):
                if not re.search(rf"^{field}: *\S", note, re.M):
                    refuse(name, f"{field}: is missing under {title[:60]}")
        for line in note.split("\n"):
            if len(line) > LONG_LINE:
                refuse(name, f"{len(line)} characters in one line: {line[:60]}")


def main(args):
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if len(args) > 1 and args[0] == "--room":
        for path in args[1:]:
            check_room(Path(path))
        count = len(args) - 1
    elif len(args) == 1 and not args[0].startswith("-"):
        count = check_brain(Path(args[0]), None)
    elif len(args) == 3 and args[1] == "--old":
        count = check_brain(Path(args[0]), Path(args[2]))
    else:
        sys.exit(__doc__)
    print(f"{count} files, {refused} refused" + ("" if refused else ": OK to write"))
    return 1 if refused else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
