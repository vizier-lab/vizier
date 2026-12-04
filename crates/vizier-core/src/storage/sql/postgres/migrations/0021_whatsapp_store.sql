-- A linked WhatsApp device's protocol state. The same shape as the SQLite
-- `init_whatsapp_schema`; every value is an encrypted envelope.
CREATE TABLE whatsapp_store (
    integration_id TEXT COLLATE "C" NOT NULL,
    space          TEXT COLLATE "C" NOT NULL,
    item           TEXT COLLATE "C" NOT NULL,
    value          TEXT NOT NULL,
    PRIMARY KEY (integration_id, space, item)
);
