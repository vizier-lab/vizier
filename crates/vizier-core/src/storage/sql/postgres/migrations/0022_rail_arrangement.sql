-- Each person's rail arrangement (agents, apps and folders), one JSON document per person. The
-- same shape as the SQLite `init_rail_schema`.

CREATE TABLE rail_arrangement (
    user_id    TEXT COLLATE "C" PRIMARY KEY REFERENCES "user"(user_id) ON DELETE CASCADE,
    body       TEXT NOT NULL,
    updated_at TEXT COLLATE "C" NOT NULL
);
