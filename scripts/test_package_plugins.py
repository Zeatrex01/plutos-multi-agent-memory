import hashlib
import json
from pathlib import Path
import runpy
import tempfile
import unittest
from zipfile import ZipFile

ROOT = Path(__file__).resolve().parents[1]
package = runpy.run_path(str(ROOT / "scripts/package-plugins.py"))
build, source = package["build"], package["SOURCE"]
skill = "skills/plutos-recall/SKILL.md"


class Packaging(unittest.TestCase):
    def test_installable_layouts(self):
        market = json.loads((ROOT / ".claude-plugin/marketplace.json").read_bytes())
        entries = [p["source"] for p in market["plugins"] if p["name"] == "plutos-context"]
        self.assertEqual(entries, ["./plugins/plutos-context"])
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp) / "a", Path(tmp) / "b"
            build(a)
            build(b)
            with self.assertRaises(FileExistsError):
                build(a)
            version = json.loads((source / "plugin.json").read_bytes())["version"]
            expected = {f"Context-{version}.zip": "plugin.json",
                        f"Context-{version}-claude.zip": ".claude-plugin/plugin.json"}
            for line in (a / "SHA256SUMS").read_text().splitlines():
                digest, name = line.split()
                self.assertEqual((a / name).read_bytes(), (b / name).read_bytes())
                self.assertEqual(hashlib.sha256((a / name).read_bytes()).hexdigest(), digest)
                with ZipFile(a / name) as z:
                    self.assertEqual(z.namelist(), [expected.pop(name), skill,
                                     "skills/plutos-recall/agents/openai.yaml",
                                     "skills/plutos-recall/scripts/select_threads.py"]
                                     + (["README.md"] if name.endswith("-claude.zip") else []))
                    for entry in z.namelist():
                        self.assertEqual(z.read(entry).decode(), (source / entry).read_text(encoding="utf-8"))
            self.assertFalse(expected)

    def test_language_guidance_is_consistent_across_distributions(self):
        portable = ROOT / "lite" / skill
        self.assertEqual(portable.read_bytes(), (ROOT / "plugins/plutos-setup" / skill).read_bytes())
        for path in [portable, source / skill]:
            with self.subTest(path=path):
                guidance = path.read_text(encoding="utf-8").split("## Query language", 1)[1]
                self.assertIn("English", guidance)
                self.assertIn("Turkish", guidance)

    def test_code_navigation_is_shared_by_all_distributions(self):
        marker = "## Locating code"
        block = (ROOT / "lite" / skill).read_text(encoding="utf-8").split(marker, 1)[1]
        self.assertIn("plutos --project-id ID lookup ROOT", block)
        self.assertIn("plutos_code_lookup", block)
        for path in (source / skill, ROOT / "plugins/plutos-setup" / skill):
            self.assertEqual(path.read_text(encoding="utf-8").split(marker, 1)[1], block)

    def test_reject_mismatched_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name in [*package["SKILL_FILES"], "README.md", "plugin.json", ".claude-plugin/plugin.json"]:
                (root / name).parent.mkdir(parents=True, exist_ok=True)
                (root / name).write_bytes((source / name).read_bytes())
            (root / "plugin.json").write_text('{"name":"plutos-context","version":"0.0.0"}')
            with self.assertRaises(ValueError):
                build(root / "out", root)
            self.assertFalse((root / "out").exists())


if __name__ == "__main__":
    unittest.main()
