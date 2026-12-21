-- One bounded stream per authenticated (controller, mission, attempt).
CREATE TABLE IF NOT EXISTS attempt_events (
    job TEXT NOT NULL REFERENCES attempts(job),
    seq INTEGER NOT NULL,
    state TEXT NOT NULL,
    revision INTEGER NOT NULL,
    progress TEXT,
    at_ms INTEGER NOT NULL,
    PRIMARY KEY (job,seq)
) STRICT;
PRAGMA user_version=4;
