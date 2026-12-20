-- A history entry's plain text as a column, indexed in place.

ALTER TABLE session_history ADD COLUMN author TEXT COLLATE "C";
ALTER TABLE session_history ADD COLUMN text TEXT;
ALTER TABLE session_history
    ADD COLUMN text_tsv tsvector GENERATED ALWAYS AS (to_tsvector('simple', coalesce(text, ''))) STORED;
CREATE INDEX idx_sh_text ON session_history USING GIN (text_tsv);
