-- The task whose run first published each memory file (#939), so a task's
-- detail page can list the reports it published. Set when a file is created
-- (or recreated after a deletion) and kept through later edits, deletions
-- and renames by other tasks or by you. NULL for files a lead or a person
-- published.
ALTER TABLE memory_files ADD COLUMN published_by_task INTEGER;

-- Backfill only where the publisher is certain: the file's version 1 is
-- still retained, written by a task run, and the file was never deleted
-- since (a recreation could have a different publisher). Files whose first
-- version was pruned stay unowned rather than guessed from a later one.
UPDATE memory_files SET published_by_task = (
    SELECT l.task_id FROM memory_versions v
    JOIN runs r ON r.id = v.written_by_run
    JOIN lanes l ON l.id = r.lane_id
    WHERE v.path = memory_files.path AND v.version = 1 AND v.deleted = 0
)
WHERE NOT EXISTS (
    SELECT 1 FROM memory_versions d WHERE d.path = memory_files.path AND d.deleted = 1
);
