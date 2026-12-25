-- The secrets global MCP servers refer to. Changes to them are rows of `install_integration_event`.
-- The SQLite counterpart is in `init_integration_schema`.
CREATE TABLE global_secret (
    name       TEXT COLLATE "C" PRIMARY KEY,
    value      TEXT COLLATE "C" NOT NULL,
    created_at TEXT COLLATE "C" NOT NULL,
    updated_at TEXT COLLATE "C" NOT NULL,
    updated_by TEXT COLLATE "C" NOT NULL
);
