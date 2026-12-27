-- The library shown by the interface. At most one row has 1.
ALTER TABLE library ADD COLUMN selected INTEGER NOT NULL DEFAULT 0 CHECK (selected IN (0, 1));

-- Computed by SQLite from the columns they depend on, so never out of date.
-- Monday of the week the photo was taken: next Sunday (or today), minus 6 days.
ALTER TABLE photo ADD COLUMN week TEXT
    GENERATED ALWAYS AS (date(taken_at, 'weekday 0', '-6 days')) VIRTUAL;
-- Folder of the photo, empty at the root: the path without what follows the
-- last '/'. The inner rtrim removes every character other than '/'.
ALTER TABLE photo ADD COLUMN folder TEXT
    GENERATED ALWAYS AS (rtrim(rtrim(path, replace(path, '/', '')), '/')) VIRTUAL;

-- Only photos the gallery can show.
CREATE INDEX photo_by_week ON photo (library_id, week, taken_at)
    WHERE status = 'done' AND missing = 0;
CREATE INDEX photo_by_folder ON photo (library_id, folder, taken_at)
    WHERE status = 'done' AND missing = 0;

-- Counted every second while a scan is shown. These contain only the few rows
-- concerned, which avoids reading the whole library each time.
CREATE INDEX photo_missing ON photo (library_id)
    WHERE missing = 1 AND taken_at IS NOT NULL;
CREATE INDEX photo_failed ON photo (library_id)
    WHERE status = 'failed' AND missing = 0;
CREATE INDEX photo_incomplete ON photo (library_id)
    WHERE status = 'done' AND incomplete = 1 AND missing = 0;
