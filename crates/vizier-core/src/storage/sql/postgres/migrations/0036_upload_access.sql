-- Who an upload belongs to: the person who sent it and the conversations it was put in. The same
-- shape as the SQLite `init_upload_schema`.
CREATE TABLE upload_owner (
    file_id TEXT COLLATE "C" PRIMARY KEY,
    user_id TEXT COLLATE "C" NOT NULL
);
CREATE TABLE upload_link (
    file_id      TEXT COLLATE "C" NOT NULL,
    session_slug TEXT COLLATE "C" NOT NULL,
    agent_id     TEXT COLLATE "C" NOT NULL,
    session      TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (file_id, session_slug)
);
CREATE INDEX idx_upload_link_agent ON upload_link(agent_id);
