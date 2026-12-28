-- App scopes use project IDs. Config pins still refer to names so a project can
-- be created after the hub starts. The configured rows are rebuilt at startup.
CREATE TABLE worker_memberships (
    machine_id INTEGER NOT NULL REFERENCES machines (id),
    source TEXT NOT NULL CHECK (source IN ('app', 'config')),
    project_id INTEGER UNIQUE REFERENCES projects (id) ON DELETE CASCADE,
    config_project TEXT UNIQUE,
    PRIMARY KEY (machine_id, source),
    CHECK ((source = 'app' AND config_project IS NULL)
        OR (source = 'config' AND project_id IS NULL AND config_project IS NOT NULL))
);
INSERT INTO worker_memberships (machine_id, source, project_id)
SELECT machine_id, 'app', project_id FROM paired_workers;
INSERT INTO worker_memberships (machine_id, source)
SELECT machine_id, 'app' FROM space_workers;
DROP TABLE paired_workers;
DROP TABLE space_workers;

CREATE TABLE worker_enrollment_invites (
    secret_hash TEXT PRIMARY KEY,
    project_id INTEGER REFERENCES projects (id) ON DELETE CASCADE,
    expires_at INTEGER NOT NULL
);
INSERT INTO worker_enrollment_invites (secret_hash, project_id, expires_at)
SELECT secret_hash, project_id, expires_at FROM worker_invites;
INSERT INTO worker_enrollment_invites (secret_hash, expires_at)
SELECT secret_hash, expires_at FROM space_worker_invites;
DROP TABLE worker_invites;
DROP TABLE space_worker_invites;
