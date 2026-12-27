CREATE TABLE library (
    id          INTEGER PRIMARY KEY,
    root        TEXT    NOT NULL UNIQUE,
    -- Incremented by each inventory; see photo.last_seen_scan.
    scan_number INTEGER NOT NULL DEFAULT 1
) STRICT;

CREATE TABLE photo (
    id             INTEGER PRIMARY KEY,
    library_id     INTEGER NOT NULL REFERENCES library (id),
    -- Relative to the library root, separated by '/' on every system.
    path           TEXT    NOT NULL,
    size           INTEGER NOT NULL,
    modified_ns    INTEGER NOT NULL,
    -- 'pending' until the photo is processed.
    status         TEXT    NOT NULL,
    -- Photos not seen by the latest inventory are missing from the disk.
    last_seen_scan INTEGER NOT NULL,
    missing        INTEGER NOT NULL DEFAULT 0 CHECK (missing IN (0, 1)),
    UNIQUE (library_id, path)
) STRICT;
