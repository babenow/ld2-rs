-- M43e: общие поручения (кулдаун на весь сервер) и цели craft/deliver.
ALTER TABLE quests ADD COLUMN shared BOOLEAN NOT NULL DEFAULT FALSE;
ALTER TABLE quests ADD COLUMN cooldown_s INTEGER NOT NULL DEFAULT 0;

-- Кто и до какого момента занял общее поручение.
CREATE TABLE quest_cooldowns (
    quest_id   TEXT PRIMARY KEY REFERENCES quests (id) ON DELETE CASCADE,
    until      TIMESTAMPTZ NOT NULL,
    char_id    TEXT,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX quest_cooldowns_until_idx ON quest_cooldowns (until);
