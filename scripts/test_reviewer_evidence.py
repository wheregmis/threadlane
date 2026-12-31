"""Use two disposable Git checkouts and a fake compiler; no real external calls."""
import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

SCRIPT = Path(__file__).with_name('reviewer-evidence.py').resolve()

class Evidence(unittest.TestCase):
    def test_two_failures_preserved_not_green(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for role in ('base', 'head'):
                repo = root / role
                (repo / 'blood').mkdir(parents=True)
                # Historical baseline is a standalone package; new head is a workspace.
                if role == 'head':
                    (repo / 'workspace.blood').write_text('Workspace { members: ["blood"] }\n')
                (repo / ('marker' if role == 'head' else 'blood/marker')).write_text(role)
                subprocess.run(['git', 'init', '-q', str(repo)], check=True)
                subprocess.run(['git', '-C', str(repo), 'add', '.'], check=True)
                subprocess.run(['git', '-C', str(repo), '-c', 'user.email=fixture@example.invalid', '-c', 'user.name=Fixture', 'commit', '-qm', role], check=True)
            compiler = root / 'blood'
            compiler.write_text('#!/bin/sh\nif test "$1" = --version; then echo fixture-compiler; exit 0; fi\necho "$(cat marker): failed named test"\necho EPERM >&2\nexit 1\n')
            compiler.chmod(0o700)
            out = root / 'evidence'
            env = dict(os.environ, THREADLANE_VALIDATION_CACHE=str(root / 'blood-cache'))
            r = subprocess.run(['python3', '-B', str(SCRIPT), '--base', str(root / 'base'), '--head', str(root / 'head'), '--blood', str(compiler), '--out', str(out), '-k', 'named test'], capture_output=True, env=env)
            self.assertEqual(r.returncode, 1, r.stderr)
            result = json.loads((out / 'summary.json').read_text())
            self.assertEqual(result['results']['base']['exit'], 1)
            self.assertEqual(result['results']['head']['exit'], 1)
            self.assertIn('named test', result['command'])
            self.assertNotEqual(result['revisions']['base'], result['revisions']['head'])
            for role in ('base', 'head'):
                self.assertIn(f'{role}: failed named test', (out / f'{role}.stdout').read_text())
                self.assertIn('EPERM', (out / f'{role}.stderr').read_text())
            self.assertIn('fixture-compiler', (out/'blood-version.stdout').read_text())

if __name__ == '__main__':
    unittest.main()
