"""Filter authorized host metadata only. No host access, transcript input or storage."""
import json
import sys
from collections import Counter


def valid(value):
    return isinstance(value, str) and 0 < len(value) <= 512 and not any(
        c.isspace() or ord(c) < 32 for c in value
    )


def select(payload):
    # Host must scope both inputs to one authenticated principal.
    if not isinstance(payload, dict):
        return []
    current = payload.get("current")
    rows = payload.get("threads")
    if not isinstance(current, dict) or not isinstance(rows, list) or len(rows) > 20:
        return []
    scope = ("source", "hostId", "projectId")
    if not all(valid(current.get(k)) for k in (*scope, "id")):
        return []
    ids = Counter(r["id"] for r in rows if isinstance(r, dict) and valid(r.get("id")))
    return [
        row["id"] for row in rows
        if isinstance(row, dict) and valid(row.get("id"))
        and ids[row["id"]] == 1 and row["id"] != current["id"]
        and all(row.get(k) == current[k] for k in scope)
    ]


if __name__ == "__main__":
    data = sys.stdin.buffer.read(65537)
    try:
        print(json.dumps(select(json.loads(data)) if len(data) <= 65536 else []))
    except (ValueError, RecursionError):
        print("[]")
