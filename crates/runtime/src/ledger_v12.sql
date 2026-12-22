-- 1.6 binds each downstream task to a particular successful upstream
-- attempt. Previous workers must refuse this store rather than run a
-- consumer with missing inputs. Existing grants have no transfer rights.
ALTER TABLE grants ADD COLUMN file_policy TEXT NOT NULL DEFAULT '{}';
ALTER TABLE attempts ADD COLUMN bound_inputs TEXT NOT NULL DEFAULT '[]';
-- A request only authorizes the owner to inspect a named source share.
-- A worker-local decision and the pinned grant commit together.
CREATE TABLE project_reviews (
    id TEXT PRIMARY KEY,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    offer TEXT NOT NULL,
    expires_ms INTEGER NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending','approved','declined'))
) STRICT;
CREATE INDEX project_requests ON project_reviews(peer, state, expires_ms);
PRAGMA user_version=12;
