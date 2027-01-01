import json
from pathlib import Path
import subprocess
import sys
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "plugins/plutos-context/skills/plutos-recall/scripts/select_threads.py"
HERE = dict(source="codex", hostId="local", projectId="one", id="now")


def query(rows, current=HERE):
    result = subprocess.check_output([sys.executable, str(SCRIPT)], input=json.dumps(
        dict(current=current, threads=rows)).encode())
    return json.loads(result)


class ThreadScope(unittest.TestCase):
    def test_exact_binding_only(self):
        rows = [HERE, dict(HERE, id="ok"), dict(HERE, id="other", projectId="two"),
                dict(HERE, id="cloud", hostId="remote"), dict(HERE, id="alien", source="x"),
                dict(id="similar", title="one", cwd="/workspace"), None, dict(HERE, id=[])]
        self.assertEqual(query(rows), ["ok"])

    def test_missing_scope(self):
        for value in (None, "", " ", False):
            active = dict(HERE, projectId=value)
            self.assertEqual(query([dict(active, id="other")], active), [])

    def test_ambiguous_or_oversized(self):
        row = dict(HERE, id="ok")
        self.assertEqual(query([row, dict(row, projectId="two")]), [])
        self.assertEqual(query([dict(row, id=str(i)) for i in range(21)]), [])
        self.assertEqual(query([dict(row, title="x" * 66000)]), [])
