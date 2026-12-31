# Threadlane agent guidance

- Build and validate Blood with `make check`, `make test`, or `make build`. For a standalone
  Blood command use `python3 -B scripts/blood_cache.py run -- blood ...` so it shares the
  bounded, owned validation cache instead of leaving unbounded per-checkout stores in temp.
- For isolated compiler validation use `python3 -B scripts/blood_cache.py run --scratch-db -- blood ...` from the workspace root instead of a raw temporary `--db`. The helper owns and removes that database.
- Disposable test paths must be explicitly owned and cleaned with `trap ... EXIT` or `finally`
  on success, failure and interruption. Remove any temporary `--db` store with its directory.
- Never sweep `/tmp` or `/private/tmp`, and never delete worktrees, worktree branches, patches,
  logs, credentials or unknown files. Task worktrees belong to Threadlane's own reclamation;
  cache cleanup (`scripts/blood_cache.py clean-abandoned --allow-root ...`) only removes
  verified dead workspace compiler stores under allowed roots.
- Keep reviewer evidence outside caches and checkouts. See `blood/README.md#validation-caches-and-temporary-files`.
