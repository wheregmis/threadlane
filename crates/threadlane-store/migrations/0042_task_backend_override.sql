-- A task moved to another backend while its agent's accounts were at their
-- usage limit runs on that backend until it ends (#845).
ALTER TABLE tasks ADD COLUMN backend_override TEXT;
