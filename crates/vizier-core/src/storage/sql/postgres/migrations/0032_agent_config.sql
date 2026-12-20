-- agent_config as columns and settings. The rows are moved, the table renamed and agent_share
-- created by the same step's code.
CREATE TABLE agent_config_new (
    agent_id    TEXT COLLATE "C" PRIMARY KEY,
    name        TEXT COLLATE "C" NOT NULL,
    description TEXT COLLATE "C",
    owner_id    TEXT COLLATE "C",
    avatar_url  TEXT COLLATE "C",
    provider    TEXT COLLATE "C" NOT NULL,
    model       TEXT COLLATE "C" NOT NULL,
    settings    TEXT COLLATE "C" NOT NULL
);
