-- The plan usage each machine last reported, with when the hub received it
-- (JSON list of ReportedUsage). NULL before the first reading.
ALTER TABLE machines ADD COLUMN usage TEXT;
