-- M42: ступень качества crafted-предмета (0 — обычный, 1–4 — Улучшенный…Легендарный).
ALTER TABLE item_defs ADD COLUMN quality SMALLINT NOT NULL DEFAULT 0;
