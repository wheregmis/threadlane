-- What became of the uncommitted work of a run that ended because its host
-- was lost (#953): JSON of threadlane_core::model::KeptWork, written when
-- the next run on that host commits it and reports. NULL until then, and for
-- every other run.
ALTER TABLE runs ADD COLUMN kept_work TEXT;
