-- Local terminal state references an existing run. No keystrokes, pairing
-- invitations or unconfirmed prompts are saved.
CREATE TABLE workspace_focus (
    singleton INTEGER PRIMARY KEY CHECK (singleton=1),
    run TEXT REFERENCES runs(id),
    agent TEXT NOT NULL CHECK (agent IN ('auto','codex','claude'))
) STRICT;
INSERT INTO workspace_focus VALUES (1,NULL,'auto');
CREATE TABLE notes (
    run TEXT NOT NULL REFERENCES runs(id),
    body TEXT NOT NULL,
    created_ms INTEGER NOT NULL
) STRICT;
CREATE INDEX by_run_notes ON notes(run,created_ms);
CREATE INDEX by_run_analyses ON analyses(run,created_ms);
PRAGMA user_version=5;
