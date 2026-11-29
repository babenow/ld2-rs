-- M43: возврат материалов активного крафта при рестарте сервера.
CREATE TABLE craft_active (
    character_id TEXT PRIMARY KEY,
    inputs JSONB NOT NULL
);
