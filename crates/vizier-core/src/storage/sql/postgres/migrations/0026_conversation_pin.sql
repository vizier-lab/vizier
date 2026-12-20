-- Each person's pinned conversations, one row per pin. The same shape as the SQLite
-- `init_conversation_pin_schema`.

CREATE TABLE conversation_pin (
    user_id   TEXT COLLATE "C" NOT NULL REFERENCES "user"(user_id) ON DELETE CASCADE,
    agent_id  TEXT COLLATE "C" NOT NULL,
    channel   TEXT COLLATE "C" NOT NULL,
    pinned_at TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (user_id, agent_id, channel)
);
