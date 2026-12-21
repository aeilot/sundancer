-- Reserve the exact retest budget before launching any samples. Stage 2
-- slots cannot be scheduled until a verified selection commits atomically.
ALTER TABLE run_tasks ADD COLUMN stage INTEGER NOT NULL DEFAULT 1 CHECK(stage IN (1,2));
CREATE TABLE selections (
    run TEXT PRIMARY KEY REFERENCES runs(id),
    winners TEXT NOT NULL,
    issue TEXT,
    created_ms INTEGER NOT NULL
) STRICT;
-- A retest must repeat the same measurement on each device. Save the
-- selected groups' labels at selection time, without copying raw results.
CREATE TABLE retest_references (
    run TEXT NOT NULL REFERENCES selections(run),
    device TEXT NOT NULL,
    args TEXT NOT NULL,
    hardware TEXT NOT NULL,
    backend TEXT NOT NULL,
    unit TEXT NOT NULL,
    input TEXT NOT NULL,
    PRIMARY KEY (run, device, args)
) STRICT;
PRAGMA user_version=6;
