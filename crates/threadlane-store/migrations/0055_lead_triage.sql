-- The cheap triage model for lead wakes. A project's own setting, as JSON
-- (`{"models":{kind:model}}`), or NULL to follow the hub's configuration;
-- every existing project follows it, and the hub's default is off.
ALTER TABLE projects ADD COLUMN triage TEXT;
-- An owner routine's own triage model; NULL follows the project's setting.
ALTER TABLE timers ADD COLUMN triage_model TEXT;
