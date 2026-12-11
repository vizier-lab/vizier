-- What agents did to other agents for the people who asked. The same shape as the SQLite
-- `init_agent_change_schema`.

CREATE TABLE agent_change (
    id             TEXT COLLATE "C" PRIMARY KEY,
    agent_id       TEXT COLLATE "C" NOT NULL,
    agent_name     TEXT NOT NULL,
    owner_id       TEXT COLLATE "C",
    asked_by       TEXT COLLATE "C" NOT NULL,
    asked_by_name  TEXT NOT NULL,
    via_agent_id   TEXT COLLATE "C" NOT NULL,
    via_agent_name TEXT NOT NULL,
    session        TEXT NOT NULL,
    action         TEXT NOT NULL,
    target         TEXT,
    fields         TEXT NOT NULL,
    at             TEXT COLLATE "C" NOT NULL
);
CREATE INDEX idx_agent_change_owner ON agent_change(owner_id, at DESC);
CREATE INDEX idx_agent_change_asked_by ON agent_change(asked_by, at DESC);
CREATE INDEX idx_agent_change_agent ON agent_change(agent_id, at DESC);
