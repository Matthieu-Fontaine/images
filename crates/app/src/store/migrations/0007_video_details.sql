-- What FFmpeg finds in a video. Null if the video does not say.
ALTER TABLE photo ADD COLUMN duration_ms INTEGER;

-- Only for videos: an image could be extracted. Photos that are 'done' always
-- have a thumbnail.
ALTER TABLE photo ADD COLUMN has_thumbnail INTEGER NOT NULL DEFAULT 0
    CHECK (has_thumbnail IN (0, 1));

-- 0 until FFmpeg has looked at the video. Separate from status: FFmpeg may be
-- installed later, and a video already hashed must not be read again.
ALTER TABLE photo ADD COLUMN details_checked INTEGER NOT NULL DEFAULT 0
    CHECK (details_checked IN (0, 1));

CREATE INDEX video_unchecked ON photo (library_id, path)
    WHERE kind = 'video' AND details_checked = 0 AND status = 'done' AND missing = 0;
