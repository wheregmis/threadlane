-- Finished tasks are archived after a space-wide number of days.
-- Archiving only hides a task from the board and lists; nothing is deleted.
-- `unarchived_at` restarts the clock so an unarchived task is not archived
-- again on the next pass.
ALTER TABLE tasks ADD COLUMN archived_at INTEGER;
ALTER TABLE tasks ADD COLUMN unarchived_at INTEGER;
-- Days after which finished tasks are archived; 0 turns it off.
ALTER TABLE space ADD COLUMN archive_finished_days INTEGER NOT NULL DEFAULT 30;
