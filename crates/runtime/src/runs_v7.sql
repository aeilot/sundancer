-- One immutable fingerprint for each successful attempt being collected.
-- A collection failure is recoverable only by looking up that same attempt.
CREATE TABLE run_collections (
    run TEXT NOT NULL,
    attempt TEXT NOT NULL,
    digest TEXT NOT NULL CHECK(length(digest) = 64),
    PRIMARY KEY(run, attempt),
    FOREIGN KEY(run,attempt) REFERENCES run_attempts(run,attempt)
) STRICT;
-- Up to 1.4.0 the controller recorded a local collection error as a refusal.
-- Only this exact legacy transition after a confirmed success can be reopened.
UPDATE run_attempts AS a SET state='collection_failed'
WHERE a.state='refused' AND a.exit_code=0 AND EXISTS (
    SELECT 1 FROM run_tasks t
    WHERE t.run=a.run AND t.task=a.task AND t.state='blocked'
      AND t.reason GLOB 'collection failed: *'
);
PRAGMA user_version=7;
