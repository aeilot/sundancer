-- M3: grants may pin a Strata snapshot and draw from a named local pool.
ALTER TABLE grants ADD COLUMN snapshot TEXT;
ALTER TABLE grants ADD COLUMN run TEXT;
ALTER TABLE grants ADD COLUMN pool TEXT NOT NULL DEFAULT 'default';
-- Attempts wait in a local priority queue before they launch. M2 attempts
-- were launched on acceptance, hence the default.
ALTER TABLE attempts ADD COLUMN priority INTEGER NOT NULL DEFAULT 0;
ALTER TABLE attempts ADD COLUMN queued_ms INTEGER NOT NULL DEFAULT 0;
ALTER TABLE attempts ADD COLUMN phase TEXT NOT NULL DEFAULT 'launched'
    CHECK (phase IN ('queued', 'launched', 'finished', 'cancelled', 'denied', 'blocked'));
ALTER TABLE attempts ADD COLUMN inputs TEXT;
CREATE INDEX IF NOT EXISTS attempts_queue ON attempts(phase, priority DESC, queued_ms);
PRAGMA user_version=2;
