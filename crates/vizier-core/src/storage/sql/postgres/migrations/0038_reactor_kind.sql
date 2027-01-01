-- Agents can react too. Every reaction stored so far is a person's.
ALTER TABLE message_reaction
    ADD COLUMN IF NOT EXISTS reactor_kind TEXT COLLATE "C" NOT NULL DEFAULT 'person';
ALTER TABLE message_reaction DROP CONSTRAINT IF EXISTS message_reaction_pkey;
ALTER TABLE message_reaction ADD PRIMARY KEY (history_uid, reactor_kind, reactor_id, emoji);
