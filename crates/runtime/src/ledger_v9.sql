-- A missing queue preserves the admission policy of an existing attempt.
ALTER TABLE attempts ADD COLUMN queue_run TEXT;
ALTER TABLE attempts ADD COLUMN queue_slots INTEGER
    CHECK ((queue_run IS NULL AND queue_slots IS NULL) OR
           (queue_run IS NOT NULL AND queue_slots IS NOT NULL AND queue_slots BETWEEN 1 AND 256));
CREATE INDEX attempt_lanes ON attempts(peer,mission,queue_run) WHERE queue_run IS NOT NULL;
PRAGMA user_version=9;
