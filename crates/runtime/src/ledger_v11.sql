-- Local execution environment. An older worker must reject this schema:
-- it must never interpret a guest-only grant as native execution.
ALTER TABLE grants ADD COLUMN execution TEXT;
-- Keep grants, revocations and spent calls intact while widening the
-- provider check. Both tables are rebuilt in the same transaction with
-- foreign keys enabled. Existing grants retain the CLI default model.
ALTER TABLE agent_calls RENAME TO prior_calls;
ALTER TABLE agent_grants RENAME TO prior_grants;

CREATE TABLE agent_grants (
    id TEXT PRIMARY KEY,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    mission TEXT NOT NULL,
    agent TEXT NOT NULL CHECK (agent IN ('codex','claude','gemini','opencode')),
    max_calls INTEGER NOT NULL CHECK (max_calls BETWEEN 1 AND 100),
    expires_ms INTEGER NOT NULL,
    revoked_ms INTEGER,
    scope TEXT NOT NULL DEFAULT 'analysis' CHECK (scope IN ('analysis','plan')),
    model TEXT
) STRICT;
INSERT INTO agent_grants
    SELECT id,peer,member_rev,mission,agent,max_calls,expires_ms,revoked_ms,scope,NULL
    FROM prior_grants ORDER BY rowid;

CREATE TABLE agent_calls (
    id TEXT PRIMARY KEY,
    grant_id TEXT NOT NULL REFERENCES agent_grants(id),
    digest TEXT NOT NULL,
    started_ms INTEGER NOT NULL,
    deadline_ms INTEGER NOT NULL,
    outcome TEXT
) STRICT;
INSERT INTO agent_calls
    SELECT id,grant_id,digest,started_ms,deadline_ms,outcome FROM prior_calls;
DROP TABLE prior_calls;
DROP TABLE prior_grants;
CREATE UNIQUE INDEX agent_grant_active ON agent_grants(peer,mission,agent,scope)
    WHERE revoked_ms IS NULL;
CREATE INDEX agent_calls_grant ON agent_calls(grant_id);
PRAGMA user_version=11;
