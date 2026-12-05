-- M97: деревья талантов. Очки талантов начисляются с 10 уровня
-- (по одному за уровень: level − 9), тратятся на ранги талантов
-- (1 очко за ранг, сброс бесплатный).
CREATE TABLE character_talents (
    character_id TEXT NOT NULL REFERENCES characters (id) ON DELETE CASCADE,
    talent_id    TEXT NOT NULL,
    rank         INTEGER NOT NULL DEFAULT 1 CHECK (rank >= 1),
    PRIMARY KEY (character_id, talent_id)
);

-- Пересчёт очков талантов под новое правило (M96 начислял с 1 уровня).
-- Уровень = наибольший L (1..60), при котором суммарный опыт
-- Σ 50·(i²+i) для i=1..L−1 ≤ total_xp; порог(L) = 50·(L−1)·L·(L+1)/3.
DO $$
DECLARE
    rec RECORD;
    lvl INTEGER;
    threshold BIGINT;
BEGIN
    FOR rec IN SELECT id, total_xp FROM characters LOOP
        lvl := 1;
        WHILE lvl < 60 LOOP
            threshold := 50 * lvl * (lvl + 1) * (lvl + 2) / 3;
            EXIT WHEN rec.total_xp < threshold;
            lvl := lvl + 1;
        END LOOP;
        UPDATE characters
           SET talent_points = GREATEST(0, lvl - 9)
         WHERE id = rec.id;
    END LOOP;
END $$;
