-- One primary hosts every space (docs/one-hub-per-machine.md).
-- A stable identity for the space, set when it first starts in the service
-- or first answers a client, so a space can be renamed.
ALTER TABLE space ADD COLUMN uid TEXT;
-- Whether the worker an invite admits is trusted or a guest (§2.8).
ALTER TABLE worker_enrollment_invites ADD COLUMN trust TEXT NOT NULL DEFAULT 'trusted';
