-- Pending sources are inert text, separate from approved executable bytes.
CREATE TABLE review_inbox (
    id TEXT PRIMARY KEY,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    offer TEXT NOT NULL,
    expires_ms INTEGER NOT NULL,
    state TEXT NOT NULL CHECK (state IN ('pending','approved','declined'))
) STRICT;
CREATE INDEX reviews_by_sender ON review_inbox(peer, expires_ms);
-- On the sending device only. Holds the target identities and their join
-- revisions, so resuming delivery cannot silently target a replacement.
CREATE TABLE review_outbox (
    id TEXT PRIMARY KEY,
    delivery TEXT NOT NULL,
    expires_ms INTEGER NOT NULL
) STRICT;
PRAGMA user_version=10;
