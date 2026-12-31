"""Prove the native binding reads the selected project with a real installed CLI."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

CORE = os.getenv("PLUTOS_TEST_CORE")
BIN = os.getenv("RESEARCH_BIN")


@unittest.skipUnless(CORE and BIN, "Set PLUTOS_TEST_CORE and RESEARCH_BIN")
class RealProject(unittest.TestCase):
    def test_scope_and_replacement(self):
        with tempfile.TemporaryDirectory() as tmp:
            first, second = (Path(tmp) / name for name in ("first project", "second project"))
            env = dict(os.environ, PLUTOS_CONTEXT_BIN=CORE)

            def call(root, *args):
                raw = subprocess.check_output([CORE, *args], cwd=root, timeout=15)
                return json.loads(raw)

            def check(root):
                raw = subprocess.check_output(
                    [BIN, "call", str(root), "research_investigate", "--online"],
                    cwd=second, env=env, input=b'{"query":"wing color"}', timeout=15)
                result = json.loads(raw)
                self.assertEqual(result["requests"], 0)
                self.assertEqual(result["status"], "project_candidates")
                return [m["text"] for m in result["projectContext"]["matches"]]

            for root in (first, second):
                root.mkdir()
                call(root, "init")
            old = call(first, "remember", "Wing color is white.")
            call(second, "remember", "Wing color is green.")
            self.assertEqual(check(first), ["Wing color is white."])
            call(first, "supersede", old["id"], "Wing color is orange.")
            self.assertEqual(check(first), ["Wing color is orange."])
            self.assertEqual(check(second), ["Wing color is green."])
