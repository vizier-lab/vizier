-- Installed plugins, the versions a person approved, attempts to install one, and what each node
-- says of them. The SQLite counterpart is `init_plugin_schema`.

CREATE TABLE plugin (
    id           TEXT COLLATE "C" PRIMARY KEY,
    source_kind  TEXT COLLATE "C" NOT NULL,
    source       TEXT COLLATE "C" NOT NULL,
    reference    TEXT COLLATE "C",
    subfolder    TEXT COLLATE "C",
    secret       TEXT COLLATE "C",
    current      TEXT COLLATE "C" NOT NULL,
    previous     TEXT COLLATE "C",
    enabled      BIGINT NOT NULL,
    daily_cost   DOUBLE PRECISION,
    daily_calls  BIGINT,
    installed_by TEXT COLLATE "C" NOT NULL,
    installed_at TEXT COLLATE "C" NOT NULL,
    restarted_at TEXT COLLATE "C"
);

CREATE TABLE plugin_version (
    plugin_id   TEXT COLLATE "C" NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    fingerprint TEXT COLLATE "C" NOT NULL,
    commit_id   TEXT COLLATE "C",
    manifest    TEXT COLLATE "C" NOT NULL,
    approved_by TEXT COLLATE "C" NOT NULL,
    approved_at TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (plugin_id, fingerprint)
);

CREATE TABLE plugin_setting (
    plugin_id TEXT COLLATE "C" NOT NULL REFERENCES plugin(id) ON DELETE CASCADE,
    field     TEXT COLLATE "C" NOT NULL,
    value     TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (plugin_id, field)
);

CREATE TABLE plugin_install (
    id          TEXT COLLATE "C" PRIMARY KEY,
    plugin_id   TEXT COLLATE "C",
    is_update   BIGINT NOT NULL,
    source_kind TEXT COLLATE "C" NOT NULL,
    source      TEXT COLLATE "C" NOT NULL,
    reference   TEXT COLLATE "C",
    subfolder   TEXT COLLATE "C",
    secret      TEXT COLLATE "C",
    fingerprint TEXT COLLATE "C",
    commit_id   TEXT COLLATE "C",
    state       TEXT COLLATE "C" NOT NULL,
    problem     TEXT COLLATE "C",
    review      TEXT COLLATE "C",
    chosen      TEXT COLLATE "C" NOT NULL,
    daily_cost  DOUBLE PRECISION,
    daily_calls BIGINT,
    for_install TEXT COLLATE "C",
    started_by  TEXT COLLATE "C" NOT NULL,
    approved_by TEXT COLLATE "C",
    node        TEXT COLLATE "C",
    updated_at  TEXT COLLATE "C" NOT NULL
);

CREATE TABLE plugin_node (
    node        TEXT COLLATE "C" NOT NULL,
    plugin_id   TEXT COLLATE "C" NOT NULL,
    fingerprint TEXT COLLATE "C" NOT NULL,
    health      TEXT COLLATE "C" NOT NULL,
    at          TEXT COLLATE "C" NOT NULL,
    PRIMARY KEY (node, plugin_id)
);
