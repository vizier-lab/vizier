-- task as columns. The rows are moved and the table renamed by the same step's code.
CREATE TABLE task_new (
    id               TEXT COLLATE "C" PRIMARY KEY,
    agent_id         TEXT COLLATE "C" NOT NULL,
    slug             TEXT COLLATE "C" NOT NULL,
    is_active        BIGINT NOT NULL,
    title            TEXT COLLATE "C" NOT NULL,
    instruction      TEXT COLLATE "C" NOT NULL,
    schedule_kind    TEXT COLLATE "C" NOT NULL CHECK (schedule_kind IN ('cron', 'once')),
    schedule_cron    TEXT COLLATE "C",
    schedule_at      TEXT COLLATE "C",
    requester_kind   TEXT COLLATE "C" NOT NULL CHECK (requester_kind IN ('user', 'agent')),
    requester_id     TEXT COLLATE "C" NOT NULL,
    last_executed_at TEXT COLLATE "C",
    created_at       TEXT COLLATE "C" NOT NULL
);
