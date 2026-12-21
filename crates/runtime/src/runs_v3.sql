-- Local controller settings and proof of what was actually collected.
CREATE TABLE IF NOT EXISTS run_context (
    run TEXT PRIMARY KEY REFERENCES runs(id),
    destination TEXT NOT NULL UNIQUE,
    settings TEXT NOT NULL,
    replicated INTEGER NOT NULL,
    approved TEXT,
    paused INTEGER NOT NULL DEFAULT 0,
    supervisor TEXT
) STRICT;
CREATE TABLE IF NOT EXISTS run_observations (
    run TEXT NOT NULL,
    attempt TEXT NOT NULL,
    progress TEXT,
    detail TEXT,
    updated_ms INTEGER NOT NULL,
    PRIMARY KEY (run, attempt),
    FOREIGN KEY (run,attempt) REFERENCES run_attempts(run,attempt)
) STRICT;
CREATE TABLE IF NOT EXISTS run_receipts (
    run TEXT NOT NULL,
    task TEXT NOT NULL,
    attempt TEXT NOT NULL,
    receipt TEXT NOT NULL,
    PRIMARY KEY (run,task),
    FOREIGN KEY (run,task) REFERENCES run_tasks(run,task),
    FOREIGN KEY (run,attempt) REFERENCES run_attempts(run,attempt)
) STRICT;
CREATE INDEX IF NOT EXISTS task_queue ON run_tasks(run,state,position);
CREATE INDEX IF NOT EXISTS attempt_queue ON run_attempts(run,state);
-- Older controllers could die between updating an attempt and its task.
-- Recollect a known valid result. Leave ambiguous outcomes for inspection.
UPDATE run_tasks SET state='blocked',reason='interrupted legacy transition, verify before retry'
 WHERE state='active' AND NOT EXISTS (
    SELECT 1 FROM run_attempts AS a WHERE a.run=run_tasks.run AND a.task=run_tasks.task
        AND a.state IN ('submitting','accepted','queued','starting','running','collecting'));
PRAGMA user_version=3;
