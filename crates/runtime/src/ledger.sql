CREATE TABLE IF NOT EXISTS grants (
    id TEXT PRIMARY KEY,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    mission TEXT NOT NULL,
    interpreter TEXT,
    script TEXT NOT NULL,
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    args TEXT NOT NULL,
    timeout_secs INTEGER,
    created_ms INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL,
    revoked_ms INTEGER
) STRICT;
CREATE TABLE IF NOT EXISTS attempts (
    peer TEXT NOT NULL,
    mission TEXT NOT NULL,
    attempt TEXT NOT NULL,
    task TEXT NOT NULL,
    grant_id TEXT NOT NULL REFERENCES grants(id),
    args TEXT NOT NULL,
    job TEXT NOT NULL UNIQUE,
    created_ms INTEGER NOT NULL,
    collected INTEGER NOT NULL DEFAULT 0 CHECK (collected IN (0, 1)),
    PRIMARY KEY (peer, mission, attempt)
) STRICT;
CREATE TABLE IF NOT EXISTS artifacts (
    id TEXT PRIMARY KEY,
    job TEXT NOT NULL REFERENCES attempts(job),
    name TEXT NOT NULL,
    size INTEGER NOT NULL,
    digest TEXT NOT NULL CHECK (length(digest) = 64),
    UNIQUE (job, name)
) STRICT;
PRAGMA user_version=1;
