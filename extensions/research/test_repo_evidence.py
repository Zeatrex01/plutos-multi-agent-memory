import subprocess, tempfile, unittest
from pathlib import Path
from repo_evidence import inspect

class History(unittest.TestCase):
    def test_depth(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            def git(*args):
                return subprocess.check_output(['git','-C',tmp,'-c','user.name=Fixture',
                    '-c','user.email=fixture@example.invalid','-c','commit.gpgsign=false',
                    '-c','core.hooksPath=disabled',*args]).decode().strip()
            git('init','-q')
            (root/'code.py').write_text('def export(): return 1')
            (root/'test.py').write_text('assert export() == 1')
            git('add','code.py','test.py')
            git('commit','-qm','initial')
            first=git('rev-parse','HEAD')
            (root/'test.py').write_text('assert unrelated()')
            git('commit','-qam','replace assertion')
            old=inspect(root,'export','code.py','test.py',first)
            self.assertEqual(old['missing'],[])
            self.assertFalse(old['testsRun'])
            current=inspect(root,'export','code.py','test.py')
            self.assertEqual(current['missing'],['test'])
            self.assertEqual(len(current['test']['history']),2)
            with self.assertRaises(ValueError):
                inspect(root,'export','../code.py','test.py')
