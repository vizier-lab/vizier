-- Each person's pinned conversations, one row per pin, by the conversation's key: its channel,
-- or `channel#topic` for a WebUI or app conversation. The same shape as the SQLite
-- `init_conversation_pin_schema`.

CREATE TABLE pinned_conversation (
    user_id      TEXT COLLATE "C" NOT NULL REFERENCES "user"(user_id) ON DELETE CASCADE,
    agent_id     TEXT COLLATE "C" NOT NULL,
    conversation TEXT COLLATE "C" NOT NULL,
    pinned_at    TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (user_id, agent_id, conversation)
);
