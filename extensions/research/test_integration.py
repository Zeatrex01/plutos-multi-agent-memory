"""Extension packaging checks. Set RESEARCH_BIN to test the built CLI."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
SRC = HERE / 'native' / 'src'


class Architecture(unittest.TestCase):
    def test_layers(self):
        for name in ('matching', 'rank', 'window', 'context'):
            source = (SRC / (name + '.rs')).read_text()
            for edge in ('ureq', 'web::', 'storage::', 'Engine', 'discover::'):
                self.assertNotIn(edge, source, name)
        for name in ('local', 'engine'):
            self.assertLess(len((SRC / (name + '.rs')).read_text().splitlines()), 550)
        self.assertNotIn('plutos-research', (HERE.parents[1] / 'lite/Cargo.toml').read_text())

    def test_release_version(self):
        version = (HERE / 'native/Cargo.toml').read_text().split('version="')[1].split('"')[0]
        self.assertIn('plutos-research ' + version, (SRC / 'main.rs').read_text())
        self.assertIn(version, (HERE / 'README.md').read_text())


@unittest.skipUnless(os.environ.get('RESEARCH_BIN'), 'set RESEARCH_BIN for CLI tests')
class Binding(unittest.TestCase):
    def test_local_first(self):
        with tempfile.TemporaryDirectory() as root:
            env = os.environ.copy()
            env.pop('PLUTOS_CONTEXT_BIN', None)
            def run(**args):
                result = subprocess.run(
                    [os.environ['RESEARCH_BIN'], 'call', root, 'research_investigate', '--online'],
                    env=env, input=json.dumps(dict(query='orange buttons', **args)),
                    capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stderr)
                data = json.loads(result.stdout)
                self.assertEqual(data['requests'], 0)
                return data
            self.assertEqual(run()['projectContext']['status'], 'unbound')
            env['PLUTOS_CONTEXT_BIN'] = './plutos'
            self.assertEqual(run()['projectContext']['status'], 'unavailable')
            if os.name == 'posix':
                p = Path(root) / 'trusted fixture'
                p.write_text('''#!/bin/sh
printf '%s' '{"matches":[{"kind":"decision","text":"Use orange buttons."}]}'
''')
                p.chmod(0o700)
                env['PLUTOS_CONTEXT_BIN'] = str(p)
                self.assertEqual(run()['status'], 'project_candidates')
                self.assertEqual(run(fresh=True)['status'], 'needs_public_topic_or_seeds')
            self.assertFalse((Path(root) / '.plutos/research').exists())
