-- M5: saved workflows and analysis decisions.
CREATE TABLE IF NOT EXISTS workflows (
    name TEXT NOT NULL,
    version INTEGER NOT NULL,
    spec TEXT NOT NULL,
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (name, version)
) STRICT;
CREATE TABLE IF NOT EXISTS analyses (
    id TEXT NOT NULL,
    step INTEGER NOT NULL,
    run TEXT NOT NULL,
    question TEXT NOT NULL,
    agent TEXT NOT NULL,
    session TEXT,
    status TEXT NOT NULL,
    message TEXT,
    output TEXT,
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (id, step)
) STRICT;
PRAGMA user_version=2;
