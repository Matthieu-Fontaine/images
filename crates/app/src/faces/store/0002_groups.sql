-- Faces that look like the same person have the same number. Null until the
-- face has been compared with the others.
ALTER TABLE face ADD COLUMN group_number INTEGER;

-- Asked for every second during an analysis. With the number inside, the
-- descriptions, a hundred times larger, are not read.
DROP INDEX face_by_photo;
CREATE INDEX face_by_photo ON face (photo, group_number);
