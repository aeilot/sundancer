-- Read-only, peer-specific access to one immutable snapshot. A share never
-- conveys execution authority, arbitrary path access or external data.
CREATE TABLE snapshot_shares(
    id TEXT PRIMARY KEY,
    snapshot TEXT NOT NULL,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    expires_ms INTEGER NOT NULL,
    revoked_ms INTEGER
) STRICT;
PRAGMA user_version=7;
