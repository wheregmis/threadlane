-- The space's default triage of lead wakes, as JSON (the same shape as a
-- project's `triage`), or NULL to follow the hub's configuration. A project
-- with its own setting overrides it; every existing space follows the hub.
ALTER TABLE space ADD COLUMN triage TEXT;
