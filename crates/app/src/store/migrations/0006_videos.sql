-- The table keeps its name, although it now holds videos too: they are found,
-- hashed, compared and moved in the same way.
ALTER TABLE photo ADD COLUMN kind TEXT NOT NULL DEFAULT 'photo'
    CHECK (kind IN ('photo', 'video'));
