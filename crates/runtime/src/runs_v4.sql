-- Projection and cursor move in the same transaction. The (run,attempt)
-- foreign key pins the device, mission and identity for this stream.
CREATE TABLE IF NOT EXISTS run_cursors (
    run TEXT NOT NULL,
    attempt TEXT NOT NULL,
    seq INTEGER NOT NULL,
    PRIMARY KEY (run,attempt),
    FOREIGN KEY (run,attempt) REFERENCES run_attempts(run,attempt)
) STRICT;
PRAGMA user_version=4;
