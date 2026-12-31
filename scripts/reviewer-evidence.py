#!/usr/bin/env python3
"""Capture paired Blood test evidence without changing reviewer permissions."""
import argparse
import json
import os
from pathlib import Path
import platform
import socket
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import blood_cache


def capture(argv, cwd, env, output):
    with output.with_suffix('.stdout').open('wb') as stdout, output.with_suffix('.stderr').open('wb') as stderr:
        try:
            return subprocess.run(argv, cwd=cwd, env=env, stdout=stdout, stderr=stderr, check=False).returncode
        except OSError as err:
            stderr.write(str(err).encode())
            return 127


def git(root, *args):
    return subprocess.check_output(['git', '-C', str(root), *args], text=True).strip()


def capabilities(out):
    result = {}
    probes = {
        'tempfile': lambda: tempfile.TemporaryFile(dir=out).close(),
        'spawn': lambda: subprocess.run(['/usr/bin/env', 'true'], check=True, capture_output=True),
        'new_process_group': lambda: subprocess.run(['/usr/bin/env', 'true'], start_new_session=True, check=True, capture_output=True),
        'loopback_bind': lambda: bind_loopback(),
    }
    for key, probe in probes.items():
        try:
            probe()
            result[key] = 'available'
        except (OSError, subprocess.SubprocessError) as err:
            result[key] = f'{type(err).__name__}: {err}'
    return result


def bind_loopback():
    with socket.socket() as sock:
        sock.bind(('127.0.0.1', 0))


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument('--base', type=Path, required=True)
    p.add_argument('--head', type=Path, required=True)
    p.add_argument('--blood', type=Path, required=True, help='Same pinned Blood binary for both worktrees')
    p.add_argument('--out', type=Path, required=True, help='New evidence directory outside both worktrees')
    p.add_argument('-k', action='append', default=[], help='Optional identical focus for each run; not full validation')
    args = p.parse_args()
    roots = [args.base.resolve(), args.head.resolve()]
    compiler = args.blood.resolve(strict=True)
    out = args.out.resolve()
    if any(out == root or root in out.parents for root in roots):
        p.error('Evidence directory must be outside both worktrees')
    if roots[0] == roots[1]:
        p.error('Provide separate clean base and head worktrees')
    revisions = {}
    for role, root in zip(('base', 'head'), roots):
        if Path(git(root, 'rev-parse', '--show-toplevel')).resolve() != root or git(root, 'status', '--porcelain'):
            p.error(f'{role} must be a clean checkout root')
        revisions[role] = git(root, 'rev-parse', 'HEAD')
    if revisions['base'] == revisions['head']:
        p.error('Base and head must be different commits')
    out.mkdir(mode=0o700, parents=False, exist_ok=False)
    env = dict(os.environ, BLOOD_NO_VERDICT_CACHE='1')
    owned_cache = None
    if os.environ.get("BLOOD_CACHE_DIR"):
        cache = blood_cache.external_cache(os.environ["BLOOD_CACHE_DIR"])
    else:
        owned_cache, cache = blood_cache.ensure_owned_root(blood_cache.cache_container())
    env["BLOOD_CACHE_DIR"] = str(cache)
    env.setdefault("BLOOD_PKG_CACHE", str(cache / "v1" / "pkgs"))
    max_gb = blood_cache.budget_gb(None)
    env.setdefault("BLOOD_CACHE_MAX_GB", str(max_gb))
    version = capture([str(compiler), '--version'], roots[0], env, out / 'blood-version')
    argv = [str(compiler), '--json', 'test', '--show-output']
    for term in args.k:
        argv += ['-k', term]
    record = {'revisions': revisions, 'command': argv, 'platform': platform.platform(),
              'machine': platform.machine(), 'version_exit': version, 'focus': args.k,
              'capabilities': capabilities(out), 'results': {}}
    path = out / 'summary.json'
    def save():
        path.write_text(json.dumps(record, indent=2) + '\n')
    save()
    if version != 0:
        return 2
    try:
        for role, root in zip(('base', 'head'), roots):
            # Preserve exact names and full diagnostics, including refusals and skips.
            working = root if (root / 'workspace.blood').is_file() else root / 'blood'
            status = capture(argv, working, env, out / role)
            record['results'][role] = {'exit': status, 'capabilities_after': capabilities(out),
                                       'revision_after': git(root, 'rev-parse', 'HEAD'),
                                       'dirty_after': bool(git(root, 'status', '--porcelain'))}
            save()
    finally:
        if owned_cache is not None:
            # Evidence stays outside the cache; only the shared compiler objects are bounded.
            blood_cache.run_prune(cache, max_gb, quiet=True)
    print('Evidence saved. Compare individual test names and diagnostics; matching failures are not passes.\n'
          'Incomplete/focused results cannot establish release readiness.')
    if any(row['exit'] != 0 or row['dirty_after'] or row['revision_after'] != revisions[role]
           for role, row in record['results'].items()):
        return 1
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
