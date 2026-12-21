-- M4: devices this node agreed to hold Mission control data with.
-- A grant for the Mission implies the same consent; this table covers
-- voters that run nothing.
CREATE TABLE voting(
    mission TEXT NOT NULL,
    peer TEXT NOT NULL,
    member_rev INTEGER NOT NULL,
    created_ms INTEGER NOT NULL,
    PRIMARY KEY (mission, peer)
) STRICT;
PRAGMA user_version=3;
