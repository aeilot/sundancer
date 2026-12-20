-- Applied inside the same transaction as schema.sql. The v1 version
-- marker has CHECK(version=1), so replace only that marker table.
ALTER TABLE jobs ADD COLUMN elapsed_ms INTEGER;
ALTER TABLE jobs ADD COLUMN cpu_ms INTEGER;
ALTER TABLE jobs ADD COLUMN peak_rss_bytes INTEGER;
ALTER TABLE jobs ADD COLUMN stdout_dropped_bytes INTEGER;
ALTER TABLE jobs ADD COLUMN stderr_dropped_bytes INTEGER;
ALTER TABLE jobs ADD COLUMN progress_json TEXT;
DROP TABLE ignition_schema;
