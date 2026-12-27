-- BLAKE3 hash of the file's content, in hexadecimal. Null until processed.
ALTER TABLE photo ADD COLUMN hash TEXT;

-- 'YYYY-MM-DDTHH:MM:SS' in local time, which is how cameras record it.
ALTER TABLE photo ADD COLUMN taken_at TEXT;
-- 'exif', or 'file' when only the file's modification date is known.
ALTER TABLE photo ADD COLUMN taken_at_source TEXT;

-- Size in pixels once upright.
ALTER TABLE photo ADD COLUMN width INTEGER;
ALTER TABLE photo ADD COLUMN height INTEGER;

-- Why the photo could not be decoded, when status is 'failed'.
ALTER TABLE photo ADD COLUMN error TEXT;
