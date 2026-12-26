-- The files that came with a worker's newest question or answer, as JSON.
ALTER TABLE subagent ADD COLUMN outcome_files TEXT COLLATE "C";
