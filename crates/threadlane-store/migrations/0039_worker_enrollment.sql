CREATE TABLE worker_invites (
    secret_hash TEXT PRIMARY KEY,
    project_id INTEGER NOT NULL REFERENCES projects (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
CREATE TABLE paired_workers (
    project_id INTEGER PRIMARY KEY REFERENCES projects (id) ON DELETE CASCADE,
    machine_id INTEGER NOT NULL UNIQUE REFERENCES machines (id)
);
