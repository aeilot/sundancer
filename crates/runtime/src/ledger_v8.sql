-- Grants created before remote planning always remain analysis-only.
ALTER TABLE agent_grants ADD COLUMN scope TEXT NOT NULL DEFAULT 'analysis'
    CHECK (scope IN ('analysis', 'plan'));
DROP INDEX agent_grant_active;
CREATE UNIQUE INDEX agent_grant_active ON agent_grants(peer,mission,agent,scope)
    WHERE revoked_ms IS NULL;
PRAGMA user_version=8;
