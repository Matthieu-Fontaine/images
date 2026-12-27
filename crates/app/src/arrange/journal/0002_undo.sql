-- The operation this one goes back on, and each photo it brings back.
ALTER TABLE operation ADD COLUMN undoes INTEGER REFERENCES operation (id);
ALTER TABLE relocation ADD COLUMN undoes INTEGER REFERENCES relocation (id);

-- Computed by SQLite, as in the index: the path without what follows the last '/'.
ALTER TABLE relocation ADD COLUMN source_folder TEXT
    GENERATED ALWAYS AS (rtrim(rtrim(source, replace(source, '/', '')), '/')) VIRTUAL;
ALTER TABLE relocation ADD COLUMN destination_folder TEXT
    GENERATED ALWAYS AS (rtrim(rtrim(destination, replace(destination, '/', '')), '/')) VIRTUAL;

CREATE INDEX relocation_by_operation ON relocation (operation_id);
CREATE INDEX relocation_by_source ON relocation (source);
CREATE INDEX relocation_by_undone ON relocation (undoes) WHERE undoes IS NOT NULL;
