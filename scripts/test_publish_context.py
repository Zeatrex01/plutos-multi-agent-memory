from pathlib import Path
import runpy
import tempfile
import unittest

import update_plugins as up
from publish_context import publish


class LocalChannel(unittest.TestCase):
    def test_review_sign_install_and_recheck(self):
        with tempfile.TemporaryDirectory() as folder:
            tmp = Path(folder)
            runpy.run_path(str(Path(__file__).with_name("package-plugins.py")))["build"](tmp/"out")
            archive, = [
                f for f in (tmp/"out").glob("*.zip") if "claude" not in f.name]
            feed = tmp/"feed.git"
            up.run(tmp, "git", "init", "--bare", "--quiet", str(feed))
            up.run(tmp, "ssh-keygen", "-q", "-t", "ed25519", "-N", "", "-f", "key")
            with self.assertRaisesRegex(ValueError, "digest"):
                publish(archive, "invalid", feed, tmp/"key")
            tag = publish(archive, up.digest(archive.read_bytes()), feed, tmp/"key")
            args = (tmp/"skills", tmp/"key.pub", feed)
            self.assertEqual(up.manage("install", *args), "Installed " + tag.split("-v")[1])
            self.assertEqual(up.manage("update", *args), "Already checked")
            self.assertEqual(up.manage("update", *args, check_now=True), "Current")
