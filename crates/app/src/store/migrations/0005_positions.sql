-- Where the photo was taken, in decimal degrees. Null if it has no position.
ALTER TABLE photo ADD COLUMN latitude REAL;
ALTER TABLE photo ADD COLUMN longitude REAL;

-- 0 until the header of the file has been read to find the position. Separate
-- from status, so that photos already processed are not decoded again.
ALTER TABLE photo ADD COLUMN position_checked INTEGER NOT NULL DEFAULT 0
    CHECK (position_checked IN (0, 1));

-- Counted every second while a scan is shown.
CREATE INDEX photo_located ON photo (library_id, status, path)
    WHERE latitude IS NOT NULL AND missing = 0;
CREATE INDEX photo_position_unchecked ON photo (library_id)
    WHERE position_checked = 0 AND missing = 0;
