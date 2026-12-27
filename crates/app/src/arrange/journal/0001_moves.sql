-- One request of the user, which may concern many photos.
CREATE TABLE operation (
    id         INTEGER PRIMARY KEY,
    -- UTC, 'YYYY-MM-DDTHH:MM:SSZ'.
    started_at TEXT NOT NULL
) STRICT;

-- One photo of an operation. Rows are never deleted: they are the history.
CREATE TABLE relocation (
    id           INTEGER PRIMARY KEY,
    operation_id INTEGER NOT NULL REFERENCES operation (id),
    -- Relative to the library root, separated by '/' on every system.
    source       TEXT    NOT NULL,
    destination  TEXT    NOT NULL,
    -- Recognise the photo after an interruption.
    size         INTEGER NOT NULL,
    modified_ns  INTEGER NOT NULL,
    -- 'planned' until the result is known.
    state        TEXT    NOT NULL DEFAULT 'planned'
                 CHECK (state IN ('planned', 'moved', 'refused', 'uncertain')),
    -- Why the photo did not move, for the user.
    reason       TEXT,
    settled_at   TEXT
) STRICT;

-- Searched each time the library opens; almost always empty.
CREATE INDEX relocation_planned ON relocation (id) WHERE state = 'planned';
