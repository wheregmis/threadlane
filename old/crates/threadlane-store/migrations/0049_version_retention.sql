-- How many versions of each memory file (notes, skills, instructions,
-- indexes) and how many runs of each routine keep their full history.
-- Older ones beyond this count are pruned; 0 keeps everything.
ALTER TABLE space ADD COLUMN keep_versions INTEGER NOT NULL DEFAULT 20;
