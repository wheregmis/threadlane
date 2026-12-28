-- A paused worker keeps its enrollment, its worktrees and the run it has, but
-- is granted no new lease until it is resumed (#885). Kept apart from `status`,
-- which follows the worker's connection.
ALTER TABLE machines ADD COLUMN paused INTEGER NOT NULL DEFAULT 0;
