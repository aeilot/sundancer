-- Agent spending is independent of script execution grants.
CREATE TABLE agent_grants (
    id TEXT PRIMARY KEY,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    mission TEXT NOT NULL,
    agent TEXT NOT NULL CHECK (agent IN ('codex','claude')),
    max_calls INTEGER NOT NULL CHECK (max_calls BETWEEN 1 AND 100),
    expires_ms INTEGER NOT NULL,
    revoked_ms INTEGER
) STRICT;
CREATE UNIQUE INDEX agent_grant_active ON agent_grants(peer,mission,agent)
    WHERE revoked_ms IS NULL;

-- A NULL outcome after a restart is uncertain and still consumes a call.
CREATE TABLE agent_calls (
    id TEXT PRIMARY KEY,
    grant_id TEXT NOT NULL REFERENCES agent_grants(id),
    digest TEXT NOT NULL,
    started_ms INTEGER NOT NULL,
    deadline_ms INTEGER NOT NULL,
    outcome TEXT
) STRICT;
CREATE INDEX agent_calls_grant ON agent_calls(grant_id);
PRAGMA user_version=6;
