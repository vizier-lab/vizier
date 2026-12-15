-- OAuth for integrations: a durable attention reason, the single-use pending authorization
-- rows, and the shared trigger source state table copied from the monitor's rows.

ALTER TABLE integration ADD COLUMN attention TEXT;

CREATE TABLE oauth_pending (
    state_hash     TEXT COLLATE "C" PRIMARY KEY,
    integration_id TEXT COLLATE "C" NOT NULL REFERENCES integration(id) ON DELETE CASCADE,
    agent_id       TEXT COLLATE "C" NOT NULL,
    person         TEXT COLLATE "C" NOT NULL,
    redirect_uri   TEXT NOT NULL,
    code_verifier  TEXT NOT NULL,
    created_at     BIGINT NOT NULL,
    expires_at     BIGINT NOT NULL,
    used_at        BIGINT
);
CREATE INDEX idx_oauth_pending_expires ON oauth_pending(expires_at);

CREATE TABLE trigger_source_state (
    trigger_id    TEXT COLLATE "C" PRIMARY KEY,
    state         TEXT,
    next_run_at   BIGINT,
    last_run_at   BIGINT,
    failures      INTEGER NOT NULL DEFAULT 0,
    failed_at     BIGINT,
    last_error    TEXT
);

INSERT INTO trigger_source_state
    (trigger_id, state, next_run_at, last_run_at, failures, failed_at, last_error)
SELECT trigger_id, COALESCE(state, '{}'), next_check_at, last_check_at, failures, failed_at, last_error
FROM trigger_monitor
ON CONFLICT (trigger_id) DO NOTHING;
