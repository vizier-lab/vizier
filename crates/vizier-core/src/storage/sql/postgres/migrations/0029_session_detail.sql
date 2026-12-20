-- session_detail as columns. The rows are moved and the table renamed by the same step's code.
CREATE TABLE session_detail_new (
    id           TEXT COLLATE "C" PRIMARY KEY,
    agent_id     TEXT COLLATE "C" NOT NULL,
    channel      TEXT COLLATE "C" NOT NULL,
    channel_json TEXT COLLATE "C" NOT NULL,
    topic        TEXT COLLATE "C",
    title        TEXT COLLATE "C" NOT NULL,
    is_thinking  BIGINT NOT NULL DEFAULT 0
);
