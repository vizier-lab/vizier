-- Run once, when the database is first created: Vizier needs pgvector and does not create
-- extensions itself.
CREATE EXTENSION IF NOT EXISTS vector;
