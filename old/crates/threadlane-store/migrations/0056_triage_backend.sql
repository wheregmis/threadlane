-- The backend that runs an owner routine's own triage model; NULL runs it on
-- the hub machine's first free backend, as every routine set before this did.
-- A project's setting keeps its backends in its `triage` JSON.
ALTER TABLE timers ADD COLUMN triage_backend TEXT;
