-- Photos already analysed, even those without a face. Named by their content, so
-- moving, renaming or copying a photo changes nothing here.
CREATE TABLE photo (
    -- BLAKE3 hash of the file, in hexadecimal.
    hash   TEXT    PRIMARY KEY,
    -- Which models and settings gave the answer; see METHOD in store.rs.
    method INTEGER NOT NULL
) STRICT, WITHOUT ROWID;

CREATE TABLE face (
    id          INTEGER PRIMARY KEY,
    photo       TEXT    NOT NULL REFERENCES photo (hash),
    -- Frame, in shares of the sides of the upright photo.
    left        REAL    NOT NULL,
    top         REAL    NOT NULL,
    width       REAL    NOT NULL,
    height      REAL    NOT NULL,
    -- How sure the detection is, from 0 to 1.
    score       REAL    NOT NULL,
    -- 32-bit numbers, least significant byte first.
    description BLOB    NOT NULL
) STRICT;

CREATE INDEX face_by_photo ON face (photo);
