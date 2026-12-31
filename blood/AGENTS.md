This is the application member of the Blood workspace (`package.blood` + `.blood` files). The compiler pin and dependency lock live at the repository root.
Run `blood guide` for syntax/laws, `blood guide std` for typed stdlib signatures, and `blood guide list` for all topics.
From the repository root, run `make check`, `make test`, and `make build` (or prefix standalone Blood commands with
`python3 -B scripts/blood_cache.py run --`) so validation shares the bounded, owned compiler cache
described in `README.md#validation-caches-and-temporary-files`.
Validate both workspace members after edits (the compiler auto-syncs disk).

For isolated compiler validation, use `python3 -B scripts/blood_cache.py run --scratch-db -- blood ...` from the workspace root. It owns and removes the disposable database instead of leaving a raw `--db` directory.

Keep temporary validation paths owned and disposable: create them with `mktemp -d` inside an
explicit repository/temp root, remove them with `trap ... EXIT` or `finally` on failure and
interruption, and do not leave `--db` stores behind. Never sweep `/tmp`, `/private/tmp`,
worktrees, credentials, patches or logs; task worktrees are reclaimed only by Threadlane's own
cleanup. Preserve reviewer evidence outside caches, and use the official
`blood cache prune --max-gb 4` (or `make prune-cache`) for a shared cache.
To release this app, run the Blood workflow on `main`: see "Releases" in README.md. The retired Rust implementation is preserved in Git history, linked from the root README; it is no longer built or released.
