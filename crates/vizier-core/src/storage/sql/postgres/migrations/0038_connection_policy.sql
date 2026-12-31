-- What an administrator decided about connections for agents, and the agents that turned off one
-- that is on by default. The SQLite counterpart is `init_integration_schema`.

CREATE TABLE connection_policy (
    id           TEXT COLLATE "C" PRIMARY KEY,
    subject_kind TEXT COLLATE "C" NOT NULL,
    subject      TEXT COLLATE "C" NOT NULL,
    scope        TEXT COLLATE "C" NOT NULL,
    availability TEXT COLLATE "C" NOT NULL,
    updated_by   TEXT COLLATE "C" NOT NULL,
    updated_at   TEXT COLLATE "C" NOT NULL,
    UNIQUE (subject_kind, subject, scope)
);

CREATE TABLE connection_policy_agent (
    policy_id TEXT COLLATE "C" NOT NULL REFERENCES connection_policy(id) ON DELETE CASCADE,
    agent_id  TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (policy_id, agent_id)
);

CREATE TABLE connection_policy_setting (
    policy_id TEXT COLLATE "C" NOT NULL REFERENCES connection_policy(id) ON DELETE CASCADE,
    field     TEXT COLLATE "C" NOT NULL,
    hold      TEXT COLLATE "C" NOT NULL,
    value     TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (policy_id, field)
);

CREATE TABLE policy_opt_out (
    subject_kind TEXT COLLATE "C" NOT NULL,
    subject      TEXT COLLATE "C" NOT NULL,
    agent_id     TEXT COLLATE "C" NOT NULL,
    opted_by     TEXT COLLATE "C" NOT NULL,
    opted_at     TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (subject_kind, subject, agent_id)
);
