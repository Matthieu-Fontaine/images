-- Finds a missing photo with the same content as a new one.
CREATE INDEX photo_by_hash ON photo (library_id, hash);

-- What the latest scan could not list or read. Emptied by each inventory.
-- Photos that were read but not decoded are in photo, with status 'failed'.
CREATE TABLE scan_issue (
    id         INTEGER PRIMARY KEY,
    library_id INTEGER NOT NULL REFERENCES library (id),
    -- Relative to the library root; empty for the root itself.
    path       TEXT    NOT NULL,
    reason     TEXT    NOT NULL
) STRICT;

-- The photo can be displayed, but the end of its file is missing.
ALTER TABLE photo ADD COLUMN incomplete INTEGER NOT NULL DEFAULT 0 CHECK (incomplete IN (0, 1));

-- Photos processed before this check existed are read once more.
UPDATE photo SET status = 'pending' WHERE status = 'done' AND missing = 0;
