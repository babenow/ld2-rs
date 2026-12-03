-- M70b: выкуп проданных торговцу вещей (последние 20 лотов на персонажа).
CREATE TABLE shop_buyback (
    id           TEXT PRIMARY KEY DEFAULT ('bb_' || gen_random_uuid()::text),
    character_id TEXT NOT NULL REFERENCES characters (id) ON DELETE CASCADE,
    npc_id       TEXT NOT NULL,
    currency     TEXT NOT NULL,
    item         JSONB NOT NULL,
    paid         BIGINT NOT NULL,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX shop_buyback_owner ON shop_buyback (character_id, npc_id, created_at DESC);
