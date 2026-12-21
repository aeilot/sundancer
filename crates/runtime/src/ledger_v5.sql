-- An empty allow-list preserves legacy grants for all portable output files.
ALTER TABLE grants ADD COLUMN outputs TEXT NOT NULL DEFAULT '[]';
ALTER TABLE grants ADD COLUMN max_runs INTEGER CHECK (max_runs > 0);
CREATE INDEX IF NOT EXISTS grant_attempts ON attempts(grant_id);
PRAGMA user_version=5;
