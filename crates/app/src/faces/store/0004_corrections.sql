-- What the user has said of the groups, so that it can be undone, the latest
-- first. One row for each action.
CREATE TABLE correction (
    -- Never used twice: the page names the correction it wants to undo.
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    -- 'name', 'join', 'remove' or 'give'.
    kind        TEXT    NOT NULL,
    -- To say what was done: names of the group before and after.
    name_before TEXT,
    name_after  TEXT,
    faces       INTEGER NOT NULL
) STRICT;

-- Group of each face before the correction.
CREATE TABLE corrected_face (
    correction   INTEGER NOT NULL REFERENCES correction (id) ON DELETE CASCADE,
    face         INTEGER NOT NULL REFERENCES face (id) ON DELETE CASCADE,
    group_number INTEGER NOT NULL,
    PRIMARY KEY (correction, face)
) STRICT, WITHOUT ROWID;
CREATE INDEX corrected_face_by_face ON corrected_face (face);
CREATE INDEX corrected_face_by_group ON corrected_face (group_number);

-- Name of a group before the correction; null if it had none.
CREATE TABLE corrected_name (
    correction   INTEGER NOT NULL REFERENCES correction (id) ON DELETE CASCADE,
    group_number INTEGER NOT NULL,
    name         TEXT,
    PRIMARY KEY (correction, group_number)
) STRICT, WITHOUT ROWID;

-- Faces that are not the person of a group: no computation may put them together.
CREATE TABLE refusal (
    face         INTEGER NOT NULL REFERENCES face (id) ON DELETE CASCADE,
    group_number INTEGER NOT NULL,
    correction   INTEGER NOT NULL REFERENCES correction (id) ON DELETE CASCADE,
    PRIMARY KEY (face, group_number)
) STRICT, WITHOUT ROWID;
CREATE INDEX refusal_by_group ON refusal (group_number);
CREATE INDEX refusal_by_correction ON refusal (correction);
