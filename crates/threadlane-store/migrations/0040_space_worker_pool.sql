-- Separate enrollment scope: existing project pins and their worktrees are untouched.
CREATE TABLE space_worker_invites (
    secret_hash TEXT PRIMARY KEY,
    expires_at INTEGER NOT NULL
);
CREATE TABLE space_workers (
    machine_id INTEGER PRIMARY KEY REFERENCES machines (id)
);
