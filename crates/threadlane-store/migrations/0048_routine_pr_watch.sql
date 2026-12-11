-- A routine may watch one pull request read-only (#910): its occurrences
-- whose pull request is as the last handled run saw it are skipped. NULL for
-- every existing routine, which keeps waking as before.
ALTER TABLE timers ADD COLUMN watch_pr TEXT;
