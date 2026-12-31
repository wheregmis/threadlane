# Persisted identity

Pure, capability-free compatibility hash for Threadlane’s persisted names.
The golden vectors fix the Blood 0.0.25 format even when the compiler changes.
The app retains its existing wrapper, so callers and persisted IDs do not move.

The root `workspace.blood` pins Blood and `package.lock` locks fetched dependencies.
From the repository root, `make check` and `make test` include the app and all local packages.
The implementation is not a cryptographic hash.
