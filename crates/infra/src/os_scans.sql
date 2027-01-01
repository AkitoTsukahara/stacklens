CREATE TABLE IF NOT EXISTS os_scans (
    id INTEGER PRIMARY KEY,
    source TEXT NOT NULL CHECK (length(source) > 0),
    unix_seconds INTEGER NOT NULL,
    outcome TEXT NOT NULL CHECK (outcome IN ('observed', 'unsupported', 'command_failed', 'invalid_output')),
    version TEXT,
    build TEXT,
    CHECK (
        (outcome = 'observed' AND version IS NOT NULL AND build IS NOT NULL)
        OR (outcome <> 'observed' AND version IS NULL AND build IS NULL)
    )
) STRICT;

CREATE INDEX IF NOT EXISTS os_scans_observed ON os_scans(id) WHERE outcome = 'observed';
