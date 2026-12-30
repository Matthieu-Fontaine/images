-- Names given by the user. A name stays when its group has no face left in the
-- library: the photos may come back.
CREATE TABLE group_name (
    group_number INTEGER PRIMARY KEY,
    name         TEXT    NOT NULL
) STRICT;

-- With all that a screen needs, so that the descriptions, twenty times larger,
-- are not read.
CREATE INDEX face_by_group
    ON face (group_number, photo, left, top, width, height, score);
