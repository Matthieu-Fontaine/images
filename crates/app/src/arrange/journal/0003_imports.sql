-- One import confirmed by the user. Apart from the moves: its files come from
-- outside the library, and it cannot be undone, since that would mean deleting.
CREATE TABLE import (
    id         INTEGER PRIMARY KEY,
    -- UTC, 'YYYY-MM-DDTHH:MM:SSZ'.
    started_at TEXT NOT NULL,
    -- Folder created for it, relative to the library root.
    folder     TEXT NOT NULL
) STRICT;

-- One file of an import. Rows are never deleted: they are the history.
CREATE TABLE import_file (
    id          INTEGER PRIMARY KEY,
    import_id   INTEGER NOT NULL REFERENCES import (id),
    -- Whole path, only to be shown: the disk may never come back.
    source      TEXT    NOT NULL,
    -- Relative to the library root, separated by '/' on every system.
    destination TEXT    NOT NULL,
    -- Of the source. Recognise the copy after an interruption.
    size        INTEGER NOT NULL,
    modified_ns INTEGER NOT NULL,
    -- 'planned' until the result is known.
    state       TEXT    NOT NULL DEFAULT 'planned'
                CHECK (state IN ('planned', 'copied', 'refused')),
    -- Why the file was not copied, for the user.
    reason      TEXT,
    settled_at  TEXT
) STRICT;

CREATE INDEX import_file_by_import ON import_file (import_id);
-- Searched each time the library opens; almost always empty.
CREATE INDEX import_file_planned ON import_file (id) WHERE state = 'planned';
