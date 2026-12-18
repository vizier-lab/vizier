-- What agents learn from their chats: how far each chat was reflected on, the journal entries,
-- and what each reflection changed. The SQLite counterpart is `init_learning_schema`.

CREATE TABLE learning_progress (
    agent_id      TEXT COLLATE "C" NOT NULL,
    channel       TEXT COLLATE "C" NOT NULL,
    topic         TEXT COLLATE "C" NOT NULL DEFAULT '',
    session       TEXT COLLATE "C" NOT NULL,
    reflected_seq BIGINT,
    due_at        BIGINT,
    running       BIGINT NOT NULL DEFAULT 0,
    reflection_id TEXT COLLATE "C",
    attempts      BIGINT NOT NULL DEFAULT 0,
    owner_node    TEXT COLLATE "C",
    owner_token   BIGINT,
    PRIMARY KEY (agent_id, channel, topic)
);
CREATE INDEX idx_learning_progress_due ON learning_progress(agent_id, due_at) WHERE due_at IS NOT NULL;

CREATE TABLE learning_entry (
    id          TEXT COLLATE "C" PRIMARY KEY,
    agent_id    TEXT COLLATE "C" NOT NULL,
    session     TEXT COLLATE "C" NOT NULL,
    learned     TEXT NOT NULL,
    noticed     TEXT NOT NULL,
    created_at  BIGINT NOT NULL,
    reviewed_by TEXT COLLATE "C",
    reviewed_at BIGINT
);
CREATE INDEX idx_learning_entry_agent ON learning_entry(agent_id, created_at);
CREATE INDEX idx_learning_entry_unreviewed ON learning_entry(agent_id, created_at) WHERE reviewed_by IS NULL;

CREATE TABLE learning_change (
    reflection_id TEXT COLLATE "C" NOT NULL,
    agent_id      TEXT COLLATE "C" NOT NULL,
    kind          TEXT COLLATE "C" NOT NULL,
    action        TEXT COLLATE "C" NOT NULL,
    bundle        TEXT COLLATE "C" NOT NULL DEFAULT '',
    name          TEXT COLLATE "C" NOT NULL,
    seq           BIGINT NOT NULL DEFAULT 0,
    at            BIGINT NOT NULL,
    PRIMARY KEY (reflection_id, kind, bundle, name, seq, action)
);
CREATE INDEX idx_learning_change_version ON learning_change(agent_id, kind, bundle, name, seq);
