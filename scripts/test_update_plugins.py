"""Offline end-to-end tests using disposable signed Git tags."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import update_plugins as up


class Updates(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.dest = self.root / "skills"
        self.skill = self.dest / "plutos-recall/SKILL.md"
        self.key = self.root / "key.pub"
        up.run(self.root, "ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", "key")
        self.git("init", "--quiet")
        for k, v in {"user.name": "Fixture", "user.email": "fixture@example.org",
                     "gpg.format": "ssh", "user.signingkey": str(self.root / "key")}.items():
            self.git("config", k, v)
        self.enterContext(patch.object(up, "ORIGIN", self.repo.as_uri()))
        self.clock = self.enterContext(patch.object(up.time, "time", return_value=100000))
        self.publish("1.0.0")

    def git(self, *args):
        return up.run(self.repo, "git", *args)

    def publish(self, version, signed=True):
        folder = self.repo / up.PLUGIN
        source = folder / "skills/plutos-recall/SKILL.md"
        source.parent.mkdir(parents=True, exist_ok=True)
        source.write_bytes(b"---\nname: plutos-recall\n---\n" + version.encode())
        for name in up.FILES[1:]:
            path = source.parent / name
            path.parent.mkdir(exist_ok=True)
            path.write_bytes(version.encode())
        (folder / "plugin.json").write_text(json.dumps(dict(name="plutos-context", version=version)))
        self.git("add", ".")
        self.git("commit", "-qm", version)
        self.git("tag", "-s" if signed else "-a", "-m", version, "context-v" + version)

    def test_daily_update_and_rollback(self):
        up.manage("install", self.dest, self.key)
        self.publish("1.1.0")
        with patch.object(up, "candidate", side_effect=AssertionError):
            self.assertEqual(up.manage("update", self.dest, self.key), "Already checked")
        self.clock.return_value += 86400
        up.manage("update", self.dest, self.key)
        self.assertTrue(self.skill.read_text().endswith("1.1.0"))
        helper = self.skill.parent / "scripts/select_threads.py"
        self.assertEqual(helper.read_text(), "1.1.0")
        up.manage("rollback", self.dest)
        self.assertEqual(helper.read_text(), "1.0.0")
        self.clock.return_value += 86400
        self.assertEqual(up.manage("update", self.dest, self.key), "Current")
        self.assertTrue(self.skill.read_text().endswith("1.0.0"))
        self.git("tag", "-d", "context-v1.1.0")
        self.clock.return_value += 86400
        with self.assertRaisesRegex(ValueError, "downgrade"):
            up.manage("update", self.dest, self.key)

    def test_private_feed_pins_source_and_rolls_back_offline(self):
        feed = self.root / "private feed.git"
        self.git("clone", "--quiet", "--bare", ".", str(feed))
        self.assertEqual(up.manage("install", self.dest, self.key, feed), "Installed 1.0.0")
        with self.assertRaisesRegex(ValueError, "feed changed"):
            up.manage("update", self.dest, self.key)
        self.publish("1.1.0")
        self.git("push", "--quiet", str(feed), "--tags")
        self.clock.return_value += 86400
        self.assertEqual(up.manage("update", self.dest, self.key, feed), "Installed 1.1.0")
        feed.rename(self.root / "offline.git")
        self.assertEqual(up.manage("rollback", self.dest), "Rolled back")
        self.assertTrue(self.skill.read_text().endswith("1.0.0"))

    def test_private_feed_requires_absolute_bare_repository(self):
        for feed in (Path("relative.git"), self.repo / ".git"):
            with self.assertRaisesRegex(ValueError, "absolute|bare"):
                up.manage("install", self.dest, self.key, feed)
        self.assertFalse(self.skill.exists())

    def test_preserve_edits(self):
        up.manage("install", self.dest, self.key)
        self.skill.write_text("personal")
        for op in ("install", "update", "rollback"):
            with self.assertRaisesRegex(ValueError, "overwrite"):
                up.manage(op, self.dest, self.key)
        self.assertEqual(self.skill.read_text(), "personal")

    def test_changed_helper(self):
        up.manage("install", self.dest, self.key)
        helper = self.skill.parent / "scripts/select_threads.py"
        helper.write_text("local")
        with self.assertRaisesRegex(ValueError, "Local edits"):
            up.manage("update", self.dest, self.key)
        self.assertEqual(helper.read_text(), "local")

    def test_retag(self):
        up.manage("install", self.dest, self.key)
        self.clock.return_value += 86400
        self.git("tag", "-f", "-s", "-m", "replacement", "context-v1.0.0")
        with self.assertRaisesRegex(ValueError, "replaced"):
            up.manage("update", self.dest, self.key)

    def test_wrong_signer_and_unsigned(self):
        up.run(self.root, "ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", "other")
        with self.assertRaises(up.subprocess.CalledProcessError):
            up.manage("install", self.dest, self.root / "other.pub")
        self.publish("1.2.0", signed=False)
        with self.assertRaisesRegex(ValueError, "signed"):
            up.manage("install", self.dest, self.key)
        self.assertFalse(self.skill.exists())

    def test_io_failure_restores_previous(self):
        up.manage("install", self.dest, self.key)
        self.publish("1.2.0")
        self.clock.return_value += 86400
        rename = Path.rename

        def fail_activation(path, target):
            if path.name == "new":
                raise OSError("write failed")
            return rename(path, target)

        with patch.object(Path, "rename", fail_activation), self.assertRaises(OSError):
            up.manage("update", self.dest, self.key)
        self.assertTrue(self.skill.read_text().endswith("1.0.0"))


if __name__ == "__main__":
    unittest.main()
