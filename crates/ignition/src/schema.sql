CREATE TABLE IF NOT EXISTS ignition_schema (
    version INTEGER PRIMARY KEY CHECK (version = 2)
) STRICT;
INSERT OR IGNORE INTO ignition_schema VALUES (2);

CREATE TABLE IF NOT EXISTS jobs (
    id TEXT PRIMARY KEY,
    fingerprint TEXT NOT NULL,
    state TEXT NOT NULL CHECK (state IN
       ('starting','running','succeeded','failed','cancelled','timed_out','unknown')),
    revision INTEGER NOT NULL DEFAULT 1,
    supervisor_pid INTEGER NOT NULL,
    pid INTEGER,
    created_ms INTEGER NOT NULL,
    updated_ms INTEGER NOT NULL,
    exit_code INTEGER,
    signal INTEGER,
    detail TEXT,
    elapsed_ms INTEGER,
    cpu_ms INTEGER,
    peak_rss_bytes INTEGER,
    stdout_dropped_bytes INTEGER,
    stderr_dropped_bytes INTEGER,
    progress_json TEXT
) STRICT;
CREATE INDEX IF NOT EXISTS jobs_created ON jobs(created_ms DESC);
CREATE INDEX IF NOT EXISTS jobs_active ON jobs(id) WHERE state IN ('starting','running');

CREATE TABLE IF NOT EXISTS job_events (
    job_id TEXT NOT NULL REFERENCES jobs(id),
    revision INTEGER NOT NULL,
    state TEXT NOT NULL,
    at_ms INTEGER NOT NULL,
    PRIMARY KEY(job_id, revision)
) STRICT;
CREATE TRIGGER IF NOT EXISTS job_initial BEFORE INSERT ON jobs
WHEN NEW.state != 'starting' OR NEW.revision != 1
BEGIN
    SELECT RAISE(ABORT, 'invalid initial job state');
END;
CREATE TRIGGER IF NOT EXISTS job_registered AFTER INSERT ON jobs BEGIN
    INSERT INTO job_events VALUES (NEW.id, NEW.revision, NEW.state, NEW.updated_ms);
END;
CREATE TRIGGER IF NOT EXISTS job_transition BEFORE UPDATE ON jobs
WHEN NEW.revision != OLD.revision + 1 OR NEW.id != OLD.id
    OR NEW.fingerprint != OLD.fingerprint OR NEW.supervisor_pid != OLD.supervisor_pid
    OR NEW.created_ms != OLD.created_ms
    OR (OLD.state = 'running' AND NEW.pid IS NOT OLD.pid) OR NOT (
        (OLD.state = 'starting' AND NEW.state IN ('running','failed','unknown'))
        OR (OLD.state = 'running' AND NEW.state IN
            ('succeeded','failed','cancelled','timed_out','unknown'))
    )
BEGIN
    SELECT RAISE(ABORT, 'invalid job transition');
END;
CREATE TRIGGER IF NOT EXISTS job_changed AFTER UPDATE ON jobs BEGIN
    INSERT INTO job_events VALUES (NEW.id, NEW.revision, NEW.state, NEW.updated_ms);
END;
