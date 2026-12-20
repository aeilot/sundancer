CREATE TABLE IF NOT EXISTS runs (
    id TEXT PRIMARY KEY,
    spec TEXT NOT NULL,
    created_ms INTEGER NOT NULL
) STRICT;
CREATE TABLE IF NOT EXISTS run_tasks (
    run TEXT NOT NULL REFERENCES runs(id),
    task TEXT NOT NULL,
    position INTEGER NOT NULL,
    args TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending', 'active', 'valid', 'failed', 'blocked')),
    reason TEXT,
    PRIMARY KEY (run, task)
) STRICT;
CREATE TABLE IF NOT EXISTS run_attempts (
    run TEXT NOT NULL REFERENCES runs(id),
    attempt TEXT NOT NULL,
    task TEXT NOT NULL,
    ordinal INTEGER NOT NULL,
    device TEXT NOT NULL,
    state TEXT NOT NULL,
    exit_code INTEGER,
    updated_ms INTEGER NOT NULL,
    PRIMARY KEY (run, attempt),
    UNIQUE (run, task, ordinal)
) STRICT;
PRAGMA user_version=1;
