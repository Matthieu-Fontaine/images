-- For the history. UTC, 'YYYY-MM-DDTHH:MM:SSZ'; null for a correction made
-- before the dates were kept.
ALTER TABLE correction ADD COLUMN made_at TEXT;
-- Null as long as it stands. Once it is undone, only this row stays: what it had
-- replaced is no longer needed.
ALTER TABLE correction ADD COLUMN undone_at TEXT;
