-- Whether the Lead's long direct replies stream to the client as they are
-- written (#860). Off by default. The streamed text is never stored: only
-- the finished reply reaches the outbox.
ALTER TABLE space ADD COLUMN stream_replies INTEGER NOT NULL DEFAULT 0;
