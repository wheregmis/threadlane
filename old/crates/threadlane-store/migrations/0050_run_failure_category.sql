-- The sanitized cause of a run that ended without committing (#934): a fixed
-- category (rate_limit, network, authentication, ...) and whether retrying
-- it unchanged is expected to work. NULL for active and committed runs, and
-- for runs that ended before this column; those are classified when read.
ALTER TABLE runs ADD COLUMN failure_category TEXT;
ALTER TABLE runs ADD COLUMN retry_safe INTEGER;
